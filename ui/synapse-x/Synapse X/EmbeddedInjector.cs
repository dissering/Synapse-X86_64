using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;

namespace Synapse_X
{
                                                                        
                                                                          
                                                                        
                                                                         
    internal static class EmbeddedInjector
    {
        private const uint ProcessCreateThread = 0x0002;
        private const uint ProcessVmOperation = 0x0008;
        private const uint ProcessVmRead = 0x0010;
        private const uint ProcessVmWrite = 0x0020;
        private const uint ProcessQueryInformation = 0x0400;
        private const uint ProcessAllAccess = 0x001F0FFF;
        private const uint MemCommit = 0x1000;
        private const uint MemReserve = 0x2000;
        private const uint MemRelease = 0x8000;
        private const uint PageNoAccess = 0x01;
        private const uint PageReadOnly = 0x02;
        private const uint PageReadWrite = 0x04;
        private const uint PageExecuteRead = 0x20;
        private const uint PageExecuteReadWrite = 0x40;
        private const uint PageExecuteWriteCopy = 0x80;
        private const uint WaitObject0 = 0;
        private const uint Th32csSnapModule = 0x00000008;
        private const uint Th32csSnapModule32 = 0x00000010;
        private const uint ImageScnMemExecute = 0x20000000;
        private const uint ImageScnMemRead = 0x40000000;
        private const uint ImageScnMemWrite = 0x80000000;
        private const uint GetModuleHandleExFromAddress = 0x00000004;
        private const uint GetModuleHandleExUnchangedReflection = 0x00000002;
        private const uint LoaderThreadTimeoutMs = 15000;
        private const uint FinalizerThreadTimeoutMs = 20000;
        private const uint MaxImageBytes = 64 * 1024 * 1024;
        private const int MaxExportBytes = 16 * 1024 * 1024;
        private const int MaxExportEntries = 1_000_000;
        private const int DllProcessAttach = 1;
        private const int DataDirExport = 0;
        private const int DataDirImport = 1;
        private const int DataDirException = 3;
        private const int DataDirReloc = 5;
        private const int DataDirTls = 9;
        private const int MaxForwarderDepth = 8;
        private const int MaxTlsCallbacks = 64;

        private static readonly Lazy<uint> LdrpHandleTlsDataRva = new Lazy<uint>(FindLdrpHandleTlsDataRva);

        internal static void Inject(int pid, byte[] dllBytes)
        {
            if (pid <= 0) throw new ArgumentOutOfRangeException(nameof(pid));
            if (IntPtr.Size != 8)
                throw new PlatformNotSupportedException("The embedded injector requires a 64-bit UI process.");
            if (dllBytes == null || dllBytes.Length < 0x100 || dllBytes.Length > MaxImageBytes)
                throw new InvalidDataException("Embedded executor image is missing or outside the size limit.");

            var pe = PeImage.Parse(dllBytes);
            var rawProcess = OpenProcess(ProcessCreateThread | ProcessQueryInformation | ProcessVmOperation |
                ProcessVmRead | ProcessVmWrite, false, pid);
            if (rawProcess == IntPtr.Zero)
                rawProcess = OpenProcess(ProcessAllAccess, false, pid);
            if (rawProcess == IntPtr.Zero)
                throw new IOException("OpenProcess failed: " + Win32Message());
            using var remote = new RemoteProcess(pid, rawProcess);
            if (!IsWow64Process(remote.Handle, out var targetWow64))
                throw new IOException("IsWow64Process failed: " + Win32Message());
            if (targetWow64)
                throw new InvalidOperationException("The selected game process is not 64-bit.");

            var image = new byte[pe.SizeOfImage];
            Buffer.BlockCopy(dllBytes, 0, image, 0, checked((int)pe.SizeOfHeaders));
            foreach (var section in pe.Sections)
            {
                if (section.SizeOfRawData == 0) continue;
                if (section.PointerToRawData > (uint)dllBytes.Length ||
                    section.SizeOfRawData > (uint)dllBytes.Length - section.PointerToRawData)
                    throw new InvalidDataException("A PE section points outside the embedded image.");
                if (section.VirtualAddress > (uint)image.Length ||
                    section.SizeOfRawData > (uint)image.Length - section.VirtualAddress)
                    throw new InvalidDataException("A PE section does not fit inside SizeOfImage.");
                Buffer.BlockCopy(dllBytes, checked((int)section.PointerToRawData), image,
                    checked((int)section.VirtualAddress), checked((int)section.SizeOfRawData));
            }

            ulong remoteBase = 0;
            bool tlsRegistered = false;
            ulong fakeTlsEntry = 0;
            MappingContext context = null;
            try
            {
                remoteBase = remote.Allocate(pe.ImageBase, pe.SizeOfImage, PageReadWrite);
                if (remoteBase == 0)
                    remoteBase = remote.Allocate(0, pe.SizeOfImage, PageReadWrite);
                if (remoteBase == 0)
                    throw new IOException("VirtualAllocEx failed while reserving the executor image: " + Win32Message());
                if (remoteBase != pe.ImageBase)
                    ApplyRelocations(image, pe, unchecked(remoteBase - pe.ImageBase));

                context = new MappingContext(remote);
                ResolveImports(image, pe, context);
                WriteImage(remote, remoteBase, image, pe);
                ProtectSections(remote, remoteBase, image.Length, pe);
                remote.FlushInstructionCache(remoteBase, pe.SizeOfImage);

                uint? tlsRva = null;
                ulong[] tlsCallbacks = Array.Empty<ulong>();
                if (pe.Directories[DataDirTls].Size != 0)
                {
                    tlsRva = ValidateTlsDirectory(image, pe, remoteBase, out tlsCallbacks);
                    fakeTlsEntry = AllocateFakeTlsEntry(remote, remoteBase, pe.SizeOfImage);
                }

                ulong exceptionTable = 0;
                uint exceptionCount = 0;
                if (pe.Directories[DataDirException].Size != 0)
                {
                    if (pe.Directories[DataDirException].Size % 12 != 0)
                        throw new InvalidDataException("Exception directory is not RUNTIME_FUNCTION aligned.");
                    if (pe.Directories[DataDirException].Rva > (uint)image.Length ||
                        pe.Directories[DataDirException].Size > (uint)image.Length - pe.Directories[DataDirException].Rva)
                        throw new InvalidDataException("Exception directory is outside the embedded image.");
                    exceptionTable = remoteBase + pe.Directories[DataDirException].Rva;
                    exceptionCount = pe.Directories[DataDirException].Size / 12;
                }

                if (tlsRva.HasValue || exceptionCount != 0)
                {
                    ulong ldrpHandleTlsData = 0;
                    if (tlsRva.HasValue)
                    {
                        var remoteNtdll = remote.FindModuleBase("ntdll.dll");
                        if (remoteNtdll == 0)
                            throw new InvalidOperationException("ntdll.dll is not loaded in the game process.");
                        ldrpHandleTlsData = checked(remoteNtdll + LdrpHandleTlsDataRva.Value);
                    }
                    ulong addFunctionTable = 0;
                    if (exceptionCount != 0)
                    {
                        var remoteNtdll = remote.FindModuleBase("ntdll.dll");
                        if (remoteNtdll == 0)
                            throw new InvalidOperationException("ntdll.dll is not loaded in the game process.");
                        addFunctionTable = context.ResolveByName(remoteNtdll, "ntdll.dll",
                            "RtlAddFunctionTable", 0);
                    }
                    RunSetup(remote, ldrpHandleTlsData, tlsRva.HasValue ? fakeTlsEntry : 0,
                        addFunctionTable, exceptionTable, exceptionCount, remoteBase, out bool tlsOk);
                    if (tlsRva.HasValue && !tlsOk)
                        throw new InvalidOperationException("LdrpHandleTlsData rejected the embedded executor TLS directory.");
                    tlsRegistered = tlsRva.HasValue;
                }

                if (tlsCallbacks.Length != 0)
                    RunTlsCallbacks(remote, remoteBase, tlsCallbacks);
                RunDllMain(remote, remoteBase, pe);
            }
            catch
            {
                if (!tlsRegistered)
                {
                    if (fakeTlsEntry != 0) remote.Free(fakeTlsEntry);
                    if (remoteBase != 0) remote.Free(remoteBase);
                }
                throw;
            }
            finally
            {
                context?.Dispose();
            }
        }

        private static void WriteImage(RemoteProcess remote, ulong remoteBase, byte[] image, PeImage pe)
        {
            remote.WriteBytes(remoteBase, image);
            remote.FlushInstructionCache(remoteBase, pe.SizeOfImage);
        }

        private static void ProtectSections(RemoteProcess remote, ulong remoteBase, int imageLength, PeImage pe)
        {
            uint headerSize = pe.Sections.Length == 0
                ? (uint)imageLength
                : Math.Min(pe.Sections[0].VirtualAddress, (uint)imageLength);
            if (headerSize != 0)
                remote.Protect(remoteBase, headerSize, PageReadOnly);
            foreach (var section in pe.Sections)
            {
                uint size = section.VirtualSize != 0 ? section.VirtualSize : section.SizeOfRawData;
                if (size == 0 || section.VirtualAddress >= (uint)imageLength) continue;
                uint bounded = Math.Min(size, (uint)imageLength - section.VirtualAddress);
                uint protect;
                if ((section.Characteristics & ImageScnMemExecute) != 0)
                {
                    if ((section.Characteristics & ImageScnMemWrite) != 0) protect = PageExecuteReadWrite;
                    else if ((section.Characteristics & ImageScnMemRead) != 0) protect = PageExecuteRead;
                    else protect = PageExecuteWriteCopy;
                }
                else if ((section.Characteristics & ImageScnMemWrite) != 0)
                    protect = PageReadWrite;
                else if ((section.Characteristics & ImageScnMemRead) != 0)
                    protect = PageReadOnly;
                else
                    protect = PageNoAccess;
                remote.Protect(remoteBase + section.VirtualAddress, bounded, protect);
            }
        }

        private static void ApplyRelocations(byte[] image, PeImage pe, ulong delta)
        {
            var reloc = pe.Directories[DataDirReloc];
            if (reloc.Size == 0)
                throw new InvalidDataException("Embedded executor has no base relocation table.");
            if (reloc.Rva > (uint)image.Length || reloc.Size > (uint)image.Length - reloc.Rva)
                throw new InvalidDataException("Base relocation directory is outside the embedded image.");
            int cursor = checked((int)reloc.Rva);
            int end = checked(cursor + (int)reloc.Size);
            while (cursor < end)
            {
                if (end - cursor < 8) throw new InvalidDataException("Truncated base relocation block.");
                uint pageRva = ReadU32(image, cursor);
                uint blockSize = ReadU32(image, cursor + 4);
                if (blockSize < 8 || blockSize > (uint)(end - cursor) || (blockSize & 1) != 0)
                    throw new InvalidDataException("Invalid base relocation block size.");
                int entries = (int)(blockSize - 8) / 2;
                for (int i = 0; i < entries; i++)
                {
                    ushort entry = ReadU16(image, cursor + 8 + i * 2);
                    int type = entry >> 12;
                    int offset = entry & 0xFFF;
                    if (type == 0) continue;
                    if (type != 10)
                        throw new InvalidDataException("Unsupported base relocation type " + type + ".");
                    ulong target = (ulong)pageRva + (uint)offset;
                    if (target + 8 > (ulong)image.Length)
                        throw new InvalidDataException("Base relocation target is outside the image.");
                    int at = checked((int)target);
                    ulong value = ReadU64(image, at);
                    WriteU64(image, at, unchecked(value + delta));
                }
                cursor += checked((int)blockSize);
            }
        }

        private static uint ValidateTlsDirectory(byte[] image, PeImage pe, ulong remoteBase,
            out ulong[] callbackAddresses)
        {
            var tls = pe.Directories[DataDirTls];
            if (tls.Rva > (uint)image.Length || tls.Size < 40 || tls.Rva > (uint)image.Length - 40)
                throw new InvalidDataException("Embedded executor TLS directory is invalid.");
            int offset = checked((int)tls.Rva);
            ulong callbacks = ReadU64(image, offset + 24);
            var parsed = new List<ulong>();
            if (callbacks != 0)
            {
                if (callbacks < remoteBase || callbacks - remoteBase > (ulong)image.Length - 8)
                    throw new InvalidDataException("TLS callback array is outside the embedded image.");
                ulong arrayOffset = callbacks - remoteBase;
                bool terminated = false;
                for (int index = 0; index < MaxTlsCallbacks; index++)
                {
                    ulong entryOffset = arrayOffset + (ulong)index * 8;
                    if (entryOffset > (ulong)image.Length || (ulong)image.Length - entryOffset < 8)
                        throw new InvalidDataException("TLS callback array exceeds the embedded image.");
                    ulong callback = ReadU64(image, checked((int)entryOffset));
                    if (callback == 0)
                    {
                        terminated = true;
                        break;
                    }
                    if (callback < remoteBase || callback - remoteBase >= (ulong)image.Length)
                        throw new InvalidDataException("A TLS callback points outside the embedded image.");
                    parsed.Add(callback);
                }
                if (!terminated)
                    throw new InvalidDataException("TLS callback array is not terminated within the supported limit.");
            }
            callbackAddresses = parsed.ToArray();
            return tls.Rva;
        }

        private static void RunTlsCallbacks(RemoteProcess remote, ulong imageBase, ulong[] callbacks)
        {
            if (callbacks == null || callbacks.Length == 0) return;
            if (callbacks.Length > MaxTlsCallbacks)
                throw new InvalidDataException("Too many TLS callbacks in the embedded executor.");
            ulong page = remote.Allocate(0, 0x1000, PageExecuteReadWrite);
            if (page == 0)
                throw new IOException("VirtualAllocEx failed for the executor TLS callback stub: " + Win32Message());
            try
            {
                var code = new List<byte>(callbacks.Length * 40 + 16);
                code.AddRange(new byte[] { 0x48, 0x83, 0xEC, 0x28 });
                foreach (ulong callback in callbacks)
                {
                    EmitMovImm64(code, 0xB9, imageBase);
                    code.AddRange(new byte[] { 0xBA, 0x01, 0x00, 0x00, 0x00 });
                    code.AddRange(new byte[] { 0x4D, 0x31, 0xC0 });
                    EmitMovImm64(code, 0xB8, callback);
                    code.AddRange(new byte[] { 0xFF, 0xD0 });
                }
                code.AddRange(new byte[] { 0x31, 0xC0 });
                code.AddRange(new byte[] { 0x48, 0x83, 0xC4, 0x28, 0xC3 });
                if (code.Count > 0x1000)
                    throw new InvalidDataException("Executor TLS callback stub exceeds its page.");
                remote.WriteBytes(page, code.ToArray());
                remote.FlushInstructionCache(page, 0x1000);
                uint result = remote.RunThread(page, 0, FinalizerThreadTimeoutMs);
                if (result != 0)
                    throw new InvalidOperationException("Executor TLS callback failed with exit code " + result + ".");
            }
            finally
            {
                remote.Free(page);
            }
        }

        private static ulong AllocateFakeTlsEntry(RemoteProcess remote, ulong imageBase, uint imageSize)
        {
            ulong entry = remote.Allocate(0, 0x1000, PageReadWrite);
            if (entry == 0)
                throw new IOException("VirtualAllocEx failed for the TLS loader entry: " + Win32Message());
            var fields = new byte[0x48];
            WriteU64(fields, 0x30, imageBase);
            WriteU32(fields, 0x40, imageSize);
            remote.WriteBytes(entry, fields);
            return entry;
        }

        private static void RunSetup(RemoteProcess remote, ulong ldrpHandleTlsData, ulong fakeTlsEntry,
            ulong addFunctionTable, ulong exceptionTable, uint exceptionCount, ulong imageBase, out bool tlsOk)
        {
            tlsOk = false;
            ulong page = remote.Allocate(0, 0x1000, PageExecuteReadWrite);
            if (page == 0)
                throw new IOException("VirtualAllocEx failed for the executor setup stub: " + Win32Message());
            try
            {
                var slots = new byte[16];
                remote.WriteBytes(page + 0x100, slots);
                var code = new List<byte>(128);
                code.AddRange(new byte[] { 0x48, 0x83, 0xEC, 0x28 });
                bool hasTls = fakeTlsEntry != 0;
                bool hasException = exceptionCount != 0;
                if (hasTls)
                {
                    EmitMovImm64(code, 0xB8, ldrpHandleTlsData);
                    EmitMovImm64(code, 0xB9, fakeTlsEntry);
                    code.AddRange(new byte[] { 0xBA, 0x01, 0x00, 0x00, 0x00 });
                    code.AddRange(new byte[] { 0xFF, 0xD0 });
                    EmitStoreRaxToSlot(code, page + 0x100);
                }
                if (hasException)
                {
                    EmitMovImm64(code, 0xB8, addFunctionTable);
                    EmitMovImm64(code, 0xB9, exceptionTable);
                    code.Add(0xBA);
                    code.Add((byte)exceptionCount);
                    code.Add((byte)(exceptionCount >> 8));
                    code.Add((byte)(exceptionCount >> 16));
                    code.Add((byte)(exceptionCount >> 24));
                    EmitMovImm64(code, 0xB8, imageBase, rex: 0x49);
                    code.AddRange(new byte[] { 0xFF, 0xD0 });
                    EmitStoreRaxToSlot(code, page + 0x108);
                }
                code.AddRange(new byte[] { 0x48, 0x83, 0xC4, 0x28, 0xC3 });
                remote.WriteBytes(page, code.ToArray());
                remote.FlushInstructionCache(page, 0x1000);
                remote.RunThread(page, 0, FinalizerThreadTimeoutMs);
                if (hasTls)
                {
                    uint status = ReadU32(remote.ReadBytes(page + 0x100, 4), 0);
                    tlsOk = unchecked((int)status) >= 0;
                }
                if (hasException)
                {
                    ulong ok = ReadU64(remote.ReadBytes(page + 0x108, 8), 0);
                    if (ok == 0) throw new InvalidOperationException("RtlAddFunctionTable rejected the executor exception table.");
                }
            }
            finally
            {
                remote.Free(page);
            }
        }

        private static void RunDllMain(RemoteProcess remote, ulong imageBase, PeImage pe)
        {
            if (pe.EntryPoint == 0 || pe.EntryPoint >= pe.SizeOfImage)
                throw new InvalidDataException("Embedded executor has an invalid entry point.");
            ulong page = remote.Allocate(0, 0x1000, PageExecuteReadWrite);
            if (page == 0)
                throw new IOException("VirtualAllocEx failed for the executor entry stub: " + Win32Message());
            try
            {
                var code = new List<byte>(96);
                code.AddRange(new byte[] { 0x48, 0x83, 0xEC, 0x28 });
                EmitMovImm64(code, 0xB8, imageBase + pe.EntryPoint);
                EmitMovImm64(code, 0xB9, imageBase);
                code.AddRange(new byte[] { 0xBA, 0x01, 0x00, 0x00, 0x00 });
                code.AddRange(new byte[] { 0x4D, 0x31, 0xC0 });
                code.AddRange(new byte[] { 0xFF, 0xD0 });
                code.AddRange(new byte[] { 0x48, 0x83, 0xC4, 0x28, 0xC3 });
                remote.WriteBytes(page, code.ToArray());
                remote.FlushInstructionCache(page, 0x1000);
                uint result = remote.RunThread(page, 0, FinalizerThreadTimeoutMs);
                if (result != 1)
                    throw new InvalidOperationException("Executor DllMain returned " + result + ".");
            }
            finally
            {
                remote.Free(page);
            }
        }

        private static void EmitMovImm64(List<byte> code, byte opcode, ulong value, byte rex = 0x48)
        {
            code.Add(rex);
            code.Add(opcode);
            for (int i = 0; i < 8; i++)
                code.Add((byte)(value >> (i * 8)));
        }

        private static void EmitStoreRaxToSlot(List<byte> code, ulong slot)
        {
            EmitMovImm64(code, 0xBA, slot, rex: 0x49);
            code.AddRange(new byte[] { 0x49, 0x89, 0x02 });
        }

        private static void ResolveImports(byte[] image, PeImage pe, MappingContext context)
        {
            var directory = pe.Directories[DataDirImport];
            if (directory.Size == 0) return;
            if (directory.Rva > (uint)image.Length || directory.Size > (uint)image.Length - directory.Rva)
                throw new InvalidDataException("Import directory is outside the embedded image.");
            int cursor = checked((int)directory.Rva);
            int end = checked(cursor + (int)directory.Size);
            for (int descriptorIndex = 0; descriptorIndex < 4096; descriptorIndex++)
            {
                if (cursor + 20 > end) throw new InvalidDataException("Truncated import descriptor.");
                uint originalFirstThunk = ReadU32(image, cursor);
                uint firstThunk = ReadU32(image, cursor + 16);
                uint nameRva = ReadU32(image, cursor + 12);
                if (originalFirstThunk == 0 && firstThunk == 0 && nameRva == 0) return;
                if (nameRva == 0 || nameRva >= (uint)image.Length || firstThunk == 0 ||
                    firstThunk >= (uint)image.Length)
                    throw new InvalidDataException("Invalid import descriptor.");
                string moduleName = ReadAscii(image, checked((int)nameRva), 256);
                ulong moduleBase = context.LoadModule(moduleName);
                uint thunkRva = originalFirstThunk != 0 ? originalFirstThunk : firstThunk;
                for (int index = 0; index < 65536; index++)
                {
                    ulong thunkAddress = (ulong)thunkRva + (ulong)index * 8;
                    if (thunkAddress + 8 > (ulong)image.Length)
                        throw new InvalidDataException("Import thunk table exceeds the embedded image.");
                    ulong thunk = ReadU64(image, checked((int)thunkAddress));
                    if (thunk == 0) break;
                    ulong resolved;
                    if ((thunk & 0x8000000000000000UL) != 0)
                    {
                        int ordinal = (int)(thunk & 0xFFFF);
                        if (ordinal <= 0) throw new InvalidDataException("Invalid import ordinal.");
                        resolved = context.ResolveByOrdinal(moduleBase, moduleName, ordinal, 0);
                    }
                    else
                    {
                        if (thunk > (ulong)image.Length - 2)
                            throw new InvalidDataException("Import name is outside the embedded image.");
                        string functionName = ReadAscii(image, checked((int)thunk + 2), 512);
                        resolved = context.ResolveByName(moduleBase, moduleName, functionName, 0);
                    }
                    ulong iatAddress = (ulong)firstThunk + (ulong)index * 8;
                    if (iatAddress + 8 > (ulong)image.Length)
                        throw new InvalidDataException("Import address table exceeds the embedded image.");
                    WriteU64(image, checked((int)iatAddress), resolved);
                }
                cursor += 20;
            }
            throw new InvalidDataException("Import descriptor table is too large.");
        }

        private static string ReadAscii(byte[] data, int offset, int maxLength)
        {
            if (offset < 0 || offset >= data.Length)
                throw new InvalidDataException("String offset is outside the image.");
            int limit = Math.Min(data.Length, offset + maxLength);
            int length = 0;
            while (offset + length < limit && data[offset + length] != 0)
            {
                byte value = data[offset + length];
                if (value < 0x20 || value > 0x7E)
                    throw new InvalidDataException("Import string contains a non-ASCII byte.");
                length++;
            }
            if (offset + length >= limit)
                throw new InvalidDataException("Import string is unterminated or too long.");
            return Encoding.ASCII.GetString(data, offset, length);
        }

        private static int LastIndexOf(byte[] data, byte[] pattern, int start, int count)
        {
            int limit = Math.Min(start + count, data.Length) - pattern.Length;
            for (int i = limit; i >= start; i--)
            {
                bool match = true;
                for (int j = 0; j < pattern.Length; j++)
                {
                    if (data[i + j] == pattern[j]) continue;
                    match = false;
                    break;
                }
                if (match) return i;
            }
            return -1;
        }

        private static uint FindLdrpHandleTlsDataRva()
        {
            string path = Path.Combine(Environment.SystemDirectory, "ntdll.dll");
            byte[] file = File.ReadAllBytes(path);
            var pe = PeImage.Parse(file);
            foreach (var section in pe.Sections)
            {
                if (section.SizeOfRawData == 0) continue;
                byte[] text = new byte[section.SizeOfRawData];
                Buffer.BlockCopy(file, checked((int)section.PointerToRawData), text, 0, text.Length);
                for (int i = 0; i + 16 <= text.Length; i++)
                {
                    if (text[i] != 0x44 || text[i + 1] != 0x8D || text[i + 3] != 0x09) continue;
                    for (int gap = 5; gap <= 24; gap++)
                    {
                        int j = i + 4 + gap;
                        if (j + 7 > text.Length) break;
                        if (text[j] != 0xB2 || text[j + 1] != 0x01 || text[j + 2] != 0x48 ||
                            text[j + 3] != 0x8B || text[j + 5] != 0x30 || text[j + 6] != 0xE8) continue;
                        int searchStart = Math.Max(0, i - 0x400);
                        int index = LastIndexOf(text, new byte[] { 0xCC, 0xCC, 0xCC }, searchStart,
                            i - searchStart);
                        if (index < 0) continue;
                        int start = index;
                        while (start < text.Length && text[start] == 0xCC) start++;
                        if (start < i)
                            return checked(section.VirtualAddress + (uint)start);
                    }
                }
            }
            throw new InvalidOperationException("Could not locate ntdll!LdrpHandleTlsData for this Windows build.");
        }

        private static string Win32Message()
        {
            int error = Marshal.GetLastWin32Error();
            return "0x" + error.ToString("X8", CultureInfo.InvariantCulture) + " (" +
                new Win32Exception(error).Message + ")";
        }

        private static ushort ReadU16(byte[] data, int offset)
        {
            if (offset < 0 || offset + 2 > data.Length) throw new InvalidDataException("Truncated image data.");
            return BinaryPrimitives.ReadUInt16LittleEndian(data.AsSpan(offset, 2));
        }

        private static uint ReadU32(byte[] data, int offset)
        {
            if (offset < 0 || offset + 4 > data.Length) throw new InvalidDataException("Truncated image data.");
            return BinaryPrimitives.ReadUInt32LittleEndian(data.AsSpan(offset, 4));
        }

        private static ulong ReadU64(byte[] data, int offset)
        {
            if (offset < 0 || offset + 8 > data.Length) throw new InvalidDataException("Truncated image data.");
            return BinaryPrimitives.ReadUInt64LittleEndian(data.AsSpan(offset, 8));
        }

        private static void WriteU16(byte[] data, int offset, ushort value)
        {
            if (offset < 0 || offset + 2 > data.Length) throw new InvalidDataException("Truncated image data.");
            BinaryPrimitives.WriteUInt16LittleEndian(data.AsSpan(offset, 2), value);
        }

        private static void WriteU32(byte[] data, int offset, uint value)
        {
            if (offset < 0 || offset + 4 > data.Length) throw new InvalidDataException("Truncated image data.");
            BinaryPrimitives.WriteUInt32LittleEndian(data.AsSpan(offset, 4), value);
        }

        private static void WriteU64(byte[] data, int offset, ulong value)
        {
            if (offset < 0 || offset + 8 > data.Length) throw new InvalidDataException("Truncated image data.");
            BinaryPrimitives.WriteUInt64LittleEndian(data.AsSpan(offset, 8), value);
        }

                            
                                                         
                                                             
        private sealed class PeImage
        {
            internal struct RvaSize
            {
                internal uint Rva;
                internal uint Size;
            }

            internal sealed class Section
            {
                internal string Name;
                internal uint VirtualSize;
                internal uint VirtualAddress;
                internal uint SizeOfRawData;
                internal uint PointerToRawData;
                internal uint Characteristics;
            }

            internal ushort Machine;
            internal uint EntryPoint;
            internal ulong ImageBase;
            internal uint SizeOfImage;
            internal uint SizeOfHeaders;
            internal Section[] Sections;
            internal RvaSize[] Directories;

            internal static PeImage Parse(byte[] file)
            {
                if (file == null || file.Length < 0x200 || file.Length > MaxImageBytes)
                    throw new InvalidDataException("PE image is missing or outside the size limit.");
                if (ReadU16(file, 0) != 0x5A4D) throw new InvalidDataException("PE image has no MZ header.");
                uint peOffsetRaw = ReadU32(file, 0x3C);
                if (peOffsetRaw < 0x40 || peOffsetRaw > 0x10000 || peOffsetRaw > (uint)file.Length - 0x108)
                    throw new InvalidDataException("PE header offset is invalid.");
                int peOffset = checked((int)peOffsetRaw);
                if (ReadU32(file, peOffset) != 0x00004550) throw new InvalidDataException("PE signature is missing.");
                ushort machine = ReadU16(file, peOffset + 4);
                if (machine != 0x8664) throw new InvalidDataException("PE image is not x86-64.");
                ushort sectionCount = ReadU16(file, peOffset + 6);
                if (sectionCount == 0 || sectionCount > 96)
                    throw new InvalidDataException("PE section count is invalid.");
                ushort optionalSize = ReadU16(file, peOffset + 20);
                if (optionalSize < 112) throw new InvalidDataException("PE optional header is too small.");
                int optional = peOffset + 24;
                if (optional + optionalSize > file.Length)
                    throw new InvalidDataException("PE optional header exceeds the file.");
                if (ReadU16(file, optional) != 0x20B)
                    throw new InvalidDataException("PE image is not a 64-bit PE32+ image.");
                uint sectionAlignment = ReadU32(file, optional + 32);
                uint fileAlignment = ReadU32(file, optional + 36);
                if (sectionAlignment == 0 || (sectionAlignment & (sectionAlignment - 1)) != 0 ||
                    fileAlignment == 0 || (fileAlignment & (fileAlignment - 1)) != 0)
                    throw new InvalidDataException("PE alignment fields are invalid.");
                var result = new PeImage
                {
                    Machine = machine,
                    EntryPoint = ReadU32(file, optional + 16),
                    ImageBase = ReadU64(file, optional + 24),
                    SizeOfImage = ReadU32(file, optional + 56),
                    SizeOfHeaders = ReadU32(file, optional + 60),
                };
                if (result.SizeOfImage == 0 || result.SizeOfImage > MaxImageBytes ||
                    result.SizeOfHeaders == 0 || result.SizeOfHeaders > result.SizeOfImage ||
                    result.SizeOfHeaders > (uint)file.Length)
                    throw new InvalidDataException("PE image or header size is invalid.");
                uint directoryCount = ReadU32(file, optional + 108);
                int storedDirectories = (int)Math.Min(directoryCount, 16u);
                if (112 + storedDirectories * 8 > optionalSize)
                    throw new InvalidDataException("PE data directory table exceeds the optional header.");
                result.Directories = new RvaSize[16];
                for (int i = 0; i < storedDirectories; i++)
                {
                    int offset = optional + 112 + i * 8;
                    result.Directories[i] = new RvaSize { Rva = ReadU32(file, offset), Size = ReadU32(file, offset + 4) };
                }
                int sectionsOffset = optional + optionalSize;
                if (sectionsOffset + sectionCount * 40 > file.Length)
                    throw new InvalidDataException("PE section headers exceed the file.");
                result.Sections = new Section[sectionCount];
                for (int i = 0; i < sectionCount; i++)
                {
                    int offset = sectionsOffset + i * 40;
                    string name = Encoding.ASCII.GetString(file, offset, 8).TrimEnd('\0');
                    uint virtualSize = ReadU32(file, offset + 8);
                    uint virtualAddress = ReadU32(file, offset + 12);
                    uint rawSize = ReadU32(file, offset + 16);
                    uint rawPointer = ReadU32(file, offset + 20);
                    uint characteristics = ReadU32(file, offset + 36);
                    if (virtualAddress > result.SizeOfImage)
                        throw new InvalidDataException("PE section layout is invalid.");
                    if (virtualSize > 0 && virtualSize > result.SizeOfImage - virtualAddress)
                        throw new InvalidDataException("PE section virtual size exceeds the image.");
                    if (rawSize > 0 && (virtualAddress > result.SizeOfImage ||
                        rawSize > result.SizeOfImage - virtualAddress))
                        throw new InvalidDataException("PE section raw size exceeds the image.");
                    if (rawSize > 0 && (rawPointer > (uint)file.Length || rawSize > (uint)file.Length - rawPointer))
                        throw new InvalidDataException("PE section raw data exceeds the file.");
                    result.Sections[i] = new Section
                    {
                        Name = name,
                        VirtualSize = virtualSize,
                        VirtualAddress = virtualAddress,
                        SizeOfRawData = rawSize,
                        PointerToRawData = rawPointer,
                        Characteristics = characteristics,
                    };
                }
                return result;
            }
        }

                                                                     
                                                             
                                                                    
        private sealed class ExportTable
        {
            internal ulong ModuleBase;

            internal sealed class Entry
            {
                internal ulong ModuleBase;
                internal uint ExportRva;
                internal byte[] Data;
                internal uint Base;
                internal uint NumberOfFunctions;
                internal uint NumberOfNames;
                internal int FunctionsOffset;
                internal int NamesOffset;
                internal int OrdinalsOffset;
            }

            internal Entry Read(RemoteProcess remote)
            {
                byte[] dos = remote.ReadBytes(ModuleBase, 0x40);
                if (ReadU16(dos, 0) != 0x5A4D)
                    throw new InvalidOperationException("Remote module has no MZ header.");
                uint peOffset = ReadU32(dos, 0x3C);
                if (peOffset < 0x40 || peOffset > 0x10000)
                    throw new InvalidOperationException("Remote module PE header offset is invalid.");
                byte[] headers = remote.ReadBytes(ModuleBase + peOffset, 0x200);
                if (ReadU32(headers, 0) != 0x00004550)
                    throw new InvalidOperationException("Remote module has no PE signature.");
                ushort magic = ReadU16(headers, 24);
                if (magic != 0x20B && magic != 0x10B)
                    throw new InvalidOperationException("Remote module has an unsupported optional header.");
                int directoryOffset = magic == 0x20B ? 24 + 112 : 24 + 96;
                if (directoryOffset + 8 > headers.Length)
                    throw new InvalidOperationException("Remote module export directory is missing.");
                uint exportRva = ReadU32(headers, directoryOffset);
                uint exportSize = ReadU32(headers, directoryOffset + 4);
                if (exportRva == 0 || exportSize < 40 || exportSize > MaxExportBytes)
                    throw new InvalidOperationException("Remote module has no export directory.");
                byte[] data = remote.ReadBytes(ModuleBase + exportRva, checked((int)exportSize));
                uint functionCount = ReadU32(data, 20);
                uint nameCount = ReadU32(data, 24);
                uint functionsRva = ReadU32(data, 28);
                uint namesRva = ReadU32(data, 32);
                uint ordinalsRva = ReadU32(data, 36);
                if (functionCount == 0 || nameCount == 0 || functionCount > MaxExportEntries ||
                    nameCount > MaxExportEntries)
                    throw new InvalidOperationException("Remote module export tables are invalid.");
                if (functionsRva < exportRva || namesRva < exportRva || ordinalsRva < exportRva)
                    throw new InvalidOperationException("Remote module export tables are outside the export directory.");
                long foff = (long)functionsRva - exportRva;
                long noff = (long)namesRva - exportRva;
                long ooff = (long)ordinalsRva - exportRva;
                if (foff + (long)functionCount * 4 > data.Length ||
                    noff + (long)nameCount * 4 > data.Length ||
                    ooff + (long)nameCount * 2 > data.Length)
                    throw new InvalidOperationException("Remote module export tables exceed the export directory.");
                return new Entry
                {
                    ExportRva = exportRva,
                    Data = data,
                    Base = ReadU32(data, 16),
                    NumberOfFunctions = functionCount,
                    NumberOfNames = nameCount,
                    FunctionsOffset = checked((int)foff),
                    NamesOffset = checked((int)noff),
                    OrdinalsOffset = checked((int)ooff),
                };
            }
        }

                                                                            
                                                             
        private sealed class MappingContext : IDisposable
        {
            private readonly RemoteProcess remote;
            private readonly ulong loadLibraryA;
            private readonly Dictionary<string, ulong> modules = new Dictionary<string, ulong>(StringComparer.OrdinalIgnoreCase);
            private readonly Dictionary<ulong, ExportTable.Entry> exports = new Dictionary<ulong, ExportTable.Entry>();
            private ulong stubPage;
            private ulong stubResult;
            private ulong stubString;

            internal MappingContext(RemoteProcess remote)
            {
                this.remote = remote;
                loadLibraryA = FindRemoteLoadLibraryA(remote);
            }

            private static ulong FindRemoteLoadLibraryA(RemoteProcess remote)
            {
                IntPtr localKernel32 = GetModuleHandleW("kernel32.dll");
                if (localKernel32 == IntPtr.Zero)
                    throw new InvalidOperationException("Local kernel32.dll is unavailable.");
                IntPtr localProc = GetProcAddress(localKernel32, "LoadLibraryA");
                if (localProc == IntPtr.Zero)
                    throw new InvalidOperationException("Local LoadLibraryA is unavailable.");
                if (!GetModuleHandleExW(GetModuleHandleExFromAddress | GetModuleHandleExUnchangedReflection,
                    localProc, out IntPtr localOwner) || localOwner == IntPtr.Zero)
                    throw new IOException("GetModuleHandleExW failed: " + Win32Message());
                var buffer = new char[1024];
                uint length = GetModuleFileNameW(localOwner, buffer, (uint)buffer.Length);
                if (length == 0 || length >= buffer.Length)
                    throw new IOException("GetModuleFileNameW failed: " + Win32Message());
                string moduleName = Path.GetFileName(new string(buffer, 0, (int)length));
                ulong remoteOwner = remote.FindModuleBase(moduleName);
                if (remoteOwner == 0)
                    throw new InvalidOperationException("Target process does not have " + moduleName + " loaded.");
                ulong localAddress = unchecked((ulong)localProc.ToInt64());
                ulong localBase = unchecked((ulong)localOwner.ToInt64());
                if (localAddress < localBase)
                    throw new InvalidOperationException("Local LoadLibraryA address is outside its module.");
                return checked(remoteOwner + (localAddress - localBase));
            }

            public void Dispose()
            {
                if (stubPage != 0)
                {
                    try { remote.Free(stubPage); } catch (IOException) { }
                    stubPage = 0;
                }
            }

            internal ulong LoadModule(string moduleName)
            {
                if (string.IsNullOrEmpty(moduleName) || moduleName.Length > 255)
                    throw new InvalidDataException("Imported module name is invalid.");
                if (modules.TryGetValue(moduleName, out ulong cached)) return cached;
                byte[] text = Encoding.ASCII.GetBytes(moduleName);
                if (text.Any(value => value < 0x20 || value > 0x7E))
                    throw new InvalidDataException("Imported module name is not ASCII.");
                EnsureStub();
                var nameBuffer = new byte[text.Length + 1];
                Buffer.BlockCopy(text, 0, nameBuffer, 0, text.Length);
                remote.WriteBytes(stubString, nameBuffer);
                remote.RunThread(stubPage, stubString, LoaderThreadTimeoutMs);
                ulong handle = ReadU64(remote.ReadBytes(stubResult, 8), 0);
                if (handle == 0)
                    throw new IOException("LoadLibraryA failed for " + moduleName + " in the game process.");
                modules[moduleName] = handle;
                return handle;
            }

            internal ulong ResolveByName(ulong moduleBase, string moduleName, string symbol, int depth)
            {
                if (string.IsNullOrEmpty(symbol) || symbol.Length > 512)
                    throw new InvalidOperationException("Import symbol name is invalid.");
                var table = GetExport(moduleBase);
                for (int i = 0; i < table.NumberOfNames; i++)
                {
                    uint nameRva = ReadU32(table.Data, table.NamesOffset + i * 4);
                    if (nameRva < table.ExportRva || nameRva - table.ExportRva >= (uint)table.Data.Length) continue;
                    int offset = checked((int)(nameRva - table.ExportRva));
                    if (!AsciiMatches(table.Data, offset, symbol)) continue;
                    int ordinalIndex = ReadU16(table.Data, table.OrdinalsOffset + i * 2);
                    if (ordinalIndex < 0 || ordinalIndex >= table.NumberOfFunctions)
                        throw new InvalidOperationException("Remote export ordinal index is invalid.");
                    uint functionRva = ReadU32(table.Data, table.FunctionsOffset + ordinalIndex * 4);
                    return ResolveFunctionRva(table, moduleName, functionRva, depth);
                }
                throw new InvalidOperationException("Export " + symbol + " was not found in " + moduleName + ".");
            }

            internal ulong ResolveByOrdinal(ulong moduleBase, string moduleName, int ordinal, int depth)
            {
                var table = GetExport(moduleBase);
                if (ordinal < (int)table.Base || (uint)(ordinal - (int)table.Base) >= table.NumberOfFunctions)
                    throw new InvalidOperationException("Ordinal " + ordinal + " was not found in " + moduleName + ".");
                uint functionRva = ReadU32(table.Data, table.FunctionsOffset +
                    (int)((uint)ordinal - table.Base) * 4);
                return ResolveFunctionRva(table, moduleName, functionRva, depth);
            }

            private ulong ResolveFunctionRva(ExportTable.Entry table, string moduleName, uint functionRva,
                int depth)
            {
                if (functionRva == 0) throw new InvalidOperationException("Remote export entry is empty.");
                if (functionRva >= table.ExportRva &&
                    functionRva - table.ExportRva < (uint)table.Data.Length)
                {
                    if (depth >= MaxForwarderDepth)
                        throw new InvalidOperationException("Export forwarder chain is too deep.");
                    int offset = checked((int)(functionRva - table.ExportRva));
                    string forwarder = ReadAscii(table.Data, offset, 512);
                    int dot = forwarder.LastIndexOf('.');
                    if (dot <= 0 || dot >= forwarder.Length - 1)
                        throw new InvalidOperationException("Invalid export forwarder in " + moduleName + ".");
                    string targetModule = forwarder.Substring(0, dot);
                    string targetSymbol = forwarder.Substring(dot + 1);
                    if (targetModule.IndexOf('.') < 0) targetModule += ".dll";
                    ulong targetBase = LoadModule(targetModule);
                    if (targetSymbol.StartsWith("#", StringComparison.Ordinal))
                    {
                        if (!int.TryParse(targetSymbol.Substring(1), NumberStyles.None,
                            CultureInfo.InvariantCulture, out int ordinal) || ordinal <= 0)
                            throw new InvalidOperationException("Invalid export forwarder ordinal.");
                        return ResolveByOrdinal(targetBase, targetModule, ordinal, depth + 1);
                    }
                    return ResolveByName(targetBase, targetModule, targetSymbol, depth + 1);
                }
                ulong address = checked(table.ModuleBase + functionRva);
                if (address == 0) throw new InvalidOperationException("Resolved export address is null.");
                return address;
            }

            private ExportTable.Entry GetExport(ulong moduleBase)
            {
                if (moduleBase == 0) throw new InvalidOperationException("Remote module base is null.");
                if (exports.TryGetValue(moduleBase, out var cached)) return cached;
                var entry = new ExportTable { ModuleBase = moduleBase }.Read(remote);
                entry.ModuleBase = moduleBase;
                exports[moduleBase] = entry;
                return entry;
            }

            private static bool AsciiMatches(byte[] data, int offset, string symbol)
            {
                for (int i = 0; i < symbol.Length; i++)
                {
                    if (offset + i >= data.Length) return false;
                    if (data[offset + i] != (byte)symbol[i]) return false;
                }
                return offset + symbol.Length < data.Length && data[offset + symbol.Length] == 0;
            }

            private void EnsureStub()
            {
                if (stubPage != 0) return;
                ulong page = remote.Allocate(0, 0x1000, PageExecuteReadWrite);
                if (page == 0)
                    throw new IOException("VirtualAllocEx failed for the module loader stub: " + Win32Message());
                stubResult = page + 0x100;
                stubString = page + 0x200;
                var code = new List<byte>(64);
                code.AddRange(new byte[] { 0x48, 0x83, 0xEC, 0x28 });
                EmitMovImm64(code, 0xB8, loadLibraryA);
                code.AddRange(new byte[] { 0xFF, 0xD0 });
                EmitMovImm64(code, 0xBA, stubResult);
                code.AddRange(new byte[] { 0x48, 0x89, 0x02 });
                code.AddRange(new byte[] { 0x48, 0x83, 0xC4, 0x28, 0xC3 });
                remote.WriteBytes(page, code.ToArray());
                remote.FlushInstructionCache(page, 0x1000);
                stubPage = page;
            }
        }

                                                                             
        private sealed class RemoteProcess : IDisposable
        {
            private readonly int pid;
            private readonly IntPtr handle;
            private bool disposed;

            internal RemoteProcess(int pid, IntPtr handle)
            {
                this.pid = pid;
                this.handle = handle;
            }

            internal IntPtr Handle => handle;

            public void Dispose()
            {
                if (disposed) return;
                disposed = true;
                CloseHandle(handle);
            }

            internal byte[] ReadBytes(ulong address, int size)
            {
                if (size < 0 || size > MaxExportBytes)
                    throw new ArgumentOutOfRangeException(nameof(size));
                var buffer = new byte[size];
                if (size == 0) return buffer;
                if (!ReadProcessMemory(handle, Address(address), buffer, (IntPtr)size, out IntPtr read) ||
                    read.ToInt64() != size)
                    throw new IOException("ReadProcessMemory failed at 0x" + address.ToString("X") + ": " +
                        Win32Message());
                return buffer;
            }

            internal void WriteBytes(ulong address, byte[] buffer)
            {
                if (buffer == null || buffer.Length == 0) return;
                if (!WriteProcessMemory(handle, Address(address), buffer, (IntPtr)buffer.Length, out IntPtr written) ||
                    written.ToInt64() != buffer.Length)
                    throw new IOException("WriteProcessMemory failed at 0x" + address.ToString("X") + ": " +
                        Win32Message());
            }

            internal ulong Allocate(ulong preferred, uint size, uint protect)
            {
                if (size == 0) return 0;
                ulong result = unchecked((ulong)VirtualAllocEx(handle, Address(preferred), (UIntPtr)size,
                    MemCommit | MemReserve, protect).ToInt64());
                return result == unchecked((ulong)-1) ? 0 : result;
            }

            internal void Free(ulong address)
            {
                if (address == 0) return;
                if (!VirtualFreeEx(handle, Address(address), UIntPtr.Zero, MemRelease))
                    throw new IOException("VirtualFreeEx failed at 0x" + address.ToString("X") + ": " +
                        Win32Message());
            }

            internal void Protect(ulong address, uint size, uint protect)
            {
                if (size == 0) return;
                if (!VirtualProtectEx(handle, Address(address), (UIntPtr)size, protect, out _))
                    throw new IOException("VirtualProtectEx failed at 0x" + address.ToString("X") + ": " +
                        Win32Message());
            }

            internal void FlushInstructionCache(ulong address, uint size)
            {
                if (!FlushInstructionCacheNative(handle, Address(address), (UIntPtr)size))
                    throw new IOException("FlushInstructionCache failed: " + Win32Message());
            }

            internal uint RunThread(ulong start, ulong parameter, uint timeoutMs)
            {
                IntPtr thread = CreateRemoteThread(handle, IntPtr.Zero, UIntPtr.Zero, Address(start),
                    Address(parameter), 0, out _);
                if (thread == IntPtr.Zero)
                    throw new IOException("CreateRemoteThread failed at 0x" + start.ToString("X") + ": " +
                        Win32Message());
                try
                {
                    uint wait = WaitForSingleObject(thread, timeoutMs);
                    if (wait != WaitObject0)
                        throw new TimeoutException("Remote thread did not finish within " + timeoutMs + " ms (wait " +
                            wait + ").");
                    if (!GetExitCodeThread(thread, out uint exitCode))
                        throw new IOException("GetExitCodeThread failed: " + Win32Message());
                    return exitCode;
                }
                finally
                {
                    CloseHandle(thread);
                }
            }

            internal ulong FindModuleBase(string moduleName)
            {
                if (string.IsNullOrWhiteSpace(moduleName))
                    throw new ArgumentException("Module name is required.", nameof(moduleName));
                IntPtr snapshot = CreateToolhelp32Snapshot(Th32csSnapModule | Th32csSnapModule32, (uint)pid);
                if (snapshot == IntPtr.Zero || snapshot == new IntPtr(-1))
                    throw new IOException("CreateToolhelp32Snapshot failed for PID " + pid + ": " + Win32Message());
                try
                {
                    var entry = new ModuleEntry32W { dwSize = (uint)Marshal.SizeOf(typeof(ModuleEntry32W)) };
                    if (!Module32FirstW(snapshot, ref entry)) return 0;
                    do
                    {
                        if (string.Equals(entry.szModule, moduleName, StringComparison.OrdinalIgnoreCase))
                            return unchecked((ulong)entry.modBaseAddr.ToInt64());
                    } while (Module32NextW(snapshot, ref entry));
                    return 0;
                }
                finally
                {
                    CloseHandle(snapshot);
                }
            }

            private static IntPtr Address(ulong address) => new IntPtr(unchecked((long)address));
        }

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct ModuleEntry32W
        {
            internal uint dwSize;
            internal uint th32ModuleID;
            internal uint th32ProcessID;
            internal uint GlblcntUsage;
            internal uint ProccntUsage;
            internal IntPtr modBaseAddr;
            internal uint modBaseSize;
            internal IntPtr hModule;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)]
            internal string szModule;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)]
            internal string szExePath;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr OpenProcess(uint access, [MarshalAs(UnmanagedType.Bool)] bool inherit,
            int processId);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool CloseHandle(IntPtr handle);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool IsWow64Process(IntPtr process, [MarshalAs(UnmanagedType.Bool)] out bool wow64);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr VirtualAllocEx(IntPtr process, IntPtr address, UIntPtr size,
            uint allocationType, uint protect);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool VirtualFreeEx(IntPtr process, IntPtr address, UIntPtr size, uint freeType);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool VirtualProtectEx(IntPtr process, IntPtr address, UIntPtr size,
            uint newProtect, out uint oldProtect);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool ReadProcessMemory(IntPtr process, IntPtr address, [Out] byte[] buffer,
            IntPtr size, out IntPtr bytesRead);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool WriteProcessMemory(IntPtr process, IntPtr address, byte[] buffer,
            IntPtr size, out IntPtr bytesWritten);

        [DllImport("kernel32.dll", SetLastError = true, EntryPoint = "FlushInstructionCache")]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool FlushInstructionCacheNative(IntPtr process, IntPtr address, UIntPtr size);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr CreateRemoteThread(IntPtr process, IntPtr threadAttributes,
            UIntPtr stackSize, IntPtr startAddress, IntPtr parameter, uint creationFlags, out uint threadId);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetExitCodeThread(IntPtr thread, out uint exitCode);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr GetModuleHandleW(string moduleName);

        [DllImport("kernel32.dll", CharSet = CharSet.Ansi, SetLastError = true, BestFitMapping = false,
            ThrowOnUnmappableChar = true)]
        private static extern IntPtr GetProcAddress(IntPtr module, string procedureName);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool GetModuleHandleExW(uint flags, IntPtr address, out IntPtr module);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern uint GetModuleFileNameW(IntPtr module, [Out] char[] fileName, uint size);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr CreateToolhelp32Snapshot(uint flags, uint processId);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool Module32FirstW(IntPtr snapshot, ref ModuleEntry32W entry);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool Module32NextW(IntPtr snapshot, ref ModuleEntry32W entry);
    }
}
