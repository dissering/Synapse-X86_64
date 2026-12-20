using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Net.Sockets;
using System.Runtime.InteropServices;

namespace Synapse_X
{
    internal static class TovekServer
    {
        private const uint JobObjectLimitKillOnJobClose = 0x00002000;
        private const int JobObjectExtendedLimitInformation = 9;
        private static readonly object Sync = new object();
        private static Process ownedServer;
        private static IntPtr ownedJob;
        private static bool exitHookRegistered;

        [StructLayout(LayoutKind.Sequential)]
        private struct BasicLimitInformation
        {
            public long PerProcessUserTimeLimit;
            public long PerJobUserTimeLimit;
            public uint LimitFlags;
            public UIntPtr MinimumWorkingSetSize;
            public UIntPtr MaximumWorkingSetSize;
            public uint ActiveProcessLimit;
            public UIntPtr Affinity;
            public uint PriorityClass;
            public uint SchedulingClass;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct IoCounters
        {
            public ulong ReadOperationCount;
            public ulong WriteOperationCount;
            public ulong OtherOperationCount;
            public ulong ReadTransferCount;
            public ulong WriteTransferCount;
            public ulong OtherTransferCount;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct ExtendedLimitInformation
        {
            public BasicLimitInformation BasicLimitInformation;
            public IoCounters IoInfo;
            public UIntPtr ProcessMemoryLimit;
            public UIntPtr JobMemoryLimit;
            public UIntPtr PeakProcessMemoryUsed;
            public UIntPtr PeakJobMemoryUsed;
        }

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr CreateJobObject(IntPtr jobAttributes, string name);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetInformationJobObject(IntPtr job, int informationClass,
            ref ExtendedLimitInformation information, uint informationLength);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);

        [DllImport("kernel32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool CloseHandle(IntPtr handle);

        private static IntPtr CreateOwnedJob()
        {
            IntPtr job = CreateJobObject(IntPtr.Zero, null);
            if (job == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            try
            {
                var limits = new ExtendedLimitInformation();
                limits.BasicLimitInformation.LimitFlags = JobObjectLimitKillOnJobClose;
                if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, ref limits,
                    (uint)Marshal.SizeOf(typeof(ExtendedLimitInformation))))
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                return job;
            }
            catch
            {
                CloseHandle(job);
                throw;
            }
        }

        private static bool IsListening()
        {
            using (var client = new TcpClient())
            {
                try
                {
                    IAsyncResult connect = client.BeginConnect("127.0.0.1", 3000, null, null);
                    if (!connect.AsyncWaitHandle.WaitOne(200)) return false;
                    client.EndConnect(connect);
                    return true;
                }
                catch (SocketException) { return false; }
            }
        }

        internal static void EnsureStarted()
        {
            string executable = Path.Combine(AppDomain.CurrentDomain.BaseDirectory,
                "tovek", "web-server.exe");
            lock (Sync)
            {
                if (ownedServer != null)
                {
                    try { if (!ownedServer.HasExited) return; }
                    catch (InvalidOperationException) { }
                    StopOwnedServerLocked();
                }
                                                                           
                if (!File.Exists(executable) || IsListening()) return;

                IntPtr job = IntPtr.Zero;
                Process server = null;
                try
                {
                                                                                   
                                                                                       
                    job = CreateOwnedJob();
                    server = Process.Start(new ProcessStartInfo(executable)
                    {
                        WorkingDirectory = Path.GetDirectoryName(executable),
                        UseShellExecute = false,
                        CreateNoWindow = true,
                        WindowStyle = ProcessWindowStyle.Hidden
                    });
                    if (server == null)
                        throw new InvalidOperationException("Tovek server did not start.");
                    if (!AssignProcessToJobObject(job, server.Handle))
                        throw new Win32Exception(Marshal.GetLastWin32Error());
                    ownedServer = server;
                    ownedJob = job;
                    server = null;
                    job = IntPtr.Zero;
                    if (!exitHookRegistered)
                    {
                        AppDomain.CurrentDomain.ProcessExit += (sender, args) => StopOwnedServer();
                        exitHookRegistered = true;
                    }
                }
                catch (Exception error)
                {
                                                                                   
                    if (server != null)
                    {
                        try { if (!server.HasExited) server.Kill(); }
                        catch (Exception stopError) { Debug.WriteLine("Tovek server stop failed: " + stopError.Message); }
                        server.Dispose();
                    }
                    if (job != IntPtr.Zero) CloseHandle(job);
                    Debug.WriteLine("Tovek server could not start: " + error.Message);
                }
            }
        }

        internal static void StopOwnedServer()
        {
            lock (Sync) StopOwnedServerLocked();
        }

        private static void StopOwnedServerLocked()
        {
            Process server = ownedServer;
            IntPtr job = ownedJob;
            ownedServer = null;
            ownedJob = IntPtr.Zero;

                                                                                   
            if (job != IntPtr.Zero && !CloseHandle(job))
                Debug.WriteLine("Tovek job close failed: " + Marshal.GetLastWin32Error());
            if (server == null) return;
            try
            {
                if (!server.HasExited && !server.WaitForExit(1000)) server.Kill();
            }
            catch (InvalidOperationException) { }
            catch (Win32Exception error) { Debug.WriteLine("Tovek server stop failed: " + error.Message); }
            finally { server.Dispose(); }
        }
    }
}
