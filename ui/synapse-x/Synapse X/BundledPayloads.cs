using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading;

namespace Synapse_X
{
                                                                          
                                                                          
                                                                         
    internal static class BundledPayloads
    {
        private const string ExecutorResource = "Synapse_X.Payload.Executor";
        private const long MaxExecutorBytes = 64L * 1024 * 1024;
        private static readonly Lazy<byte[]> ExecutorPayload = new Lazy<byte[]>(
            LoadExecutor, LazyThreadSafetyMode.ExecutionAndPublication);
        private static readonly Lazy<string> ExecutorTag = new Lazy<string>(() =>
        {
            byte[] hash = SHA256.HashData(ExecutorBytes);
            return "cpp_" + Convert.ToHexString(hash).Substring(0, 16).ToLowerInvariant();
        }, LazyThreadSafetyMode.ExecutionAndPublication);

        internal static bool HasExecutor => HasResource(ExecutorResource);

        internal static byte[] ExecutorBytes => ExecutorPayload.Value;

        internal static string ExecutorHashTag => ExecutorTag.Value;

        private static bool HasResource(string name) =>
            typeof(BundledPayloads).Assembly.GetManifestResourceNames()
                .Contains(name, StringComparer.Ordinal);

        private static byte[] LoadExecutor()
        {
            using var resource = typeof(BundledPayloads).Assembly.GetManifestResourceStream(ExecutorResource)
                ?? throw new FileNotFoundException("Bundled executor payload is missing: " + ExecutorResource);
            if (!resource.CanRead || resource.Length <= 0 || resource.Length > MaxExecutorBytes)
                throw new IOException("Bundled executor payload has an invalid size: " + ExecutorResource);
            using var copy = new MemoryStream(checked((int)resource.Length));
            resource.CopyTo(copy);
            var bytes = copy.ToArray();
            if (bytes.LongLength == 0 || bytes.LongLength > MaxExecutorBytes ||
                bytes.LongLength != resource.Length)
                throw new IOException("Bundled executor payload changed while reading: " + ExecutorResource);
            if (bytes.Length < 0x200 || bytes[0] != 0x4D || bytes[1] != 0x5A)
                throw new InvalidDataException("Bundled executor payload is not a PE image.");
            return bytes;
        }
    }
}
