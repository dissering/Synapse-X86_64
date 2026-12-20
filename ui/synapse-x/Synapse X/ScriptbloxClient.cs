using System;
using System.Collections.Generic;
using System.IO;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace Synapse_X
{
    public sealed class ScriptbloxPage
    {
        internal ScriptbloxPage(int page, int totalPages, int? nextPage,
            IReadOnlyList<ScriptbloxScript> scripts)
        {
            Page = page;
            TotalPages = totalPages;
            NextPage = nextPage;
            Scripts = scripts;
        }

        public int Page { get; }
        public int TotalPages { get; }
        public int? NextPage { get; }
        public IReadOnlyList<ScriptbloxScript> Scripts { get; }
    }

    public sealed class ScriptbloxScript
    {
        internal ScriptbloxScript() { }

        public string Id { get; internal set; } = "";
        public string Slug { get; internal set; } = "";
        public string Title { get; internal set; } = "";
        public string GameName { get; internal set; } = "";
        public long? GameId { get; internal set; }
        public string Features { get; internal set; } = "";
        public string Script { get; internal set; } = "";
        public Uri ImageUri { get; internal set; }
        public bool IsVerified { get; internal set; }
        public bool IsPatched { get; internal set; }
        public bool IsUniversal { get; internal set; }
        public bool RequiresKey { get; internal set; }
        public int Views { get; internal set; }

        public override string ToString()
        {
            return string.IsNullOrWhiteSpace(GameName) ? Title : Title + " — " + GameName;
        }
    }

    public sealed class ScriptbloxApiException : Exception
    {
        public ScriptbloxApiException(string message) : base(message) { }
    }

                                                                              
    public sealed class ScriptbloxClient : IDisposable
    {
        public const string Attribution = "Powered by ScriptBlox.com";
        private static readonly Uri BaseUri = new Uri("https://scriptblox.com/");
        private const int MaxListingBytes = 8 * 1024 * 1024;
        private const int MaxRawScriptBytes = 10 * 1024 * 1024;
        private readonly HttpClient client;
        private readonly bool ownsClient;

        public ScriptbloxClient(HttpClient httpClient = null)
        {
            client = httpClient ?? new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
            ownsClient = httpClient == null;
        }

        public Task<ScriptbloxPage> BrowseAsync(int page = 1, int pageSize = 20,
            CancellationToken cancellationToken = default)
        {
            ValidatePaging(page, pageSize);
            return FetchPageAsync("api/script/fetch?page=" + page + "&max=" + pageSize +
                "&mode=free", page, cancellationToken);
        }

        public Task<ScriptbloxPage> SearchAsync(string query, int page = 1,
            int pageSize = 20, CancellationToken cancellationToken = default)
        {
            if (string.IsNullOrWhiteSpace(query))
                throw new ArgumentException("Search text is required.", nameof(query));
            ValidatePaging(page, pageSize);
            string encoded = Uri.EscapeDataString(query.Trim());
            return FetchPageAsync("api/script/search?q=" + encoded + "&page=" + page +
                "&max=" + pageSize + "&mode=free", page, cancellationToken);
        }

        public async Task<ScriptbloxScript> GetScriptAsync(string idOrSlug,
            CancellationToken cancellationToken = default)
        {
            string route = "api/script/" + ValidateIdentifier(idOrSlug);
            string json = await GetTextAsync(route, MaxListingBytes, cancellationToken)
                .ConfigureAwait(false);
            using JsonDocument document = JsonDocument.Parse(json);
            JsonElement root = document.RootElement;
            ThrowIfApiError(root);
            if (!TryObject(root, "script", out JsonElement script))
                throw new ScriptbloxApiException("ScriptBlox returned no script details.");
            ScriptbloxScript parsed = ParseScript(script);
            if (parsed == null)
                throw new ScriptbloxApiException("ScriptBlox returned an invalid script.");
            return parsed;
        }

        public Task<string> GetRawScriptAsync(string idOrSlug,
            CancellationToken cancellationToken = default)
        {
            return GetTextAsync("api/script/raw/" + ValidateIdentifier(idOrSlug),
                MaxRawScriptBytes, cancellationToken);
        }

        public void Dispose()
        {
            if (ownsClient) client.Dispose();
        }

        private static void ValidatePaging(int page, int pageSize)
        {
            if (page < 1) throw new ArgumentOutOfRangeException(nameof(page));
            if (pageSize < 1 || pageSize > 20)
                throw new ArgumentOutOfRangeException(nameof(pageSize),
                    "ScriptBlox accepts between 1 and 20 scripts per page.");
        }

        private static string ValidateIdentifier(string idOrSlug)
        {
            if (string.IsNullOrWhiteSpace(idOrSlug) || idOrSlug.Length > 200)
                throw new ArgumentException("A ScriptBlox ID or slug is required.",
                    nameof(idOrSlug));
            string identifier = idOrSlug.Trim();
            foreach (char character in identifier)
                if (!(character >= 'a' && character <= 'z') &&
                    !(character >= 'A' && character <= 'Z') &&
                    !(character >= '0' && character <= '9') &&
                    character != '-' && character != '_')
                    throw new ArgumentException("The ScriptBlox ID or slug is invalid.",
                        nameof(idOrSlug));
            return Uri.EscapeDataString(identifier);
        }

        private async Task<ScriptbloxPage> FetchPageAsync(string route, int page,
            CancellationToken cancellationToken)
        {
            string json = await GetTextAsync(route, MaxListingBytes, cancellationToken)
                .ConfigureAwait(false);
            using JsonDocument document = JsonDocument.Parse(json);
            JsonElement root = document.RootElement;
            ThrowIfApiError(root);
            if (!TryObject(root, "result", out JsonElement result) ||
                !result.TryGetProperty("scripts", out JsonElement scripts) ||
                scripts.ValueKind != JsonValueKind.Array)
                throw new ScriptbloxApiException("ScriptBlox returned no script list.");
            var items = new List<ScriptbloxScript>();
            foreach (JsonElement entry in scripts.EnumerateArray())
            {
                ScriptbloxScript script = ParseScript(entry);
                if (script != null) items.Add(script);
            }
            int totalPages = Math.Max(0, ReadInt(result, "totalPages"));
            int next = ReadInt(result, "nextPage");
            int? nextPage = next > page ? next :
                totalPages > page ? page + 1 : (int?)null;
            return new ScriptbloxPage(page, totalPages, nextPage, items);
        }

        private async Task<string> GetTextAsync(string route, int limit,
            CancellationToken cancellationToken)
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, new Uri(BaseUri, route));
            request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue(
                route.StartsWith("api/script/raw/", StringComparison.Ordinal) ?
                    "text/plain" : "application/json"));
            request.Headers.UserAgent.ParseAdd("SynapseX-ScriptHub/1.0");
            using HttpResponseMessage response = await client.SendAsync(request,
                HttpCompletionOption.ResponseHeadersRead, cancellationToken)
                .ConfigureAwait(false);
            if (!response.IsSuccessStatusCode)
                throw new ScriptbloxApiException("ScriptBlox request failed (HTTP " +
                    (int)response.StatusCode + ").");
            if (response.Content.Headers.ContentLength > limit)
                throw new ScriptbloxApiException("ScriptBlox response exceeded the size limit.");
            using Stream stream = await response.Content.ReadAsStreamAsync(cancellationToken)
                .ConfigureAwait(false);
            using var buffer = new MemoryStream();
            byte[] chunk = new byte[16 * 1024];
            int count;
            while ((count = await stream.ReadAsync(chunk, 0, chunk.Length, cancellationToken)
                .ConfigureAwait(false)) > 0)
            {
                if (buffer.Length + count > limit)
                    throw new ScriptbloxApiException("ScriptBlox response exceeded the size limit.");
                buffer.Write(chunk, 0, count);
            }
            return Encoding.UTF8.GetString(buffer.ToArray());
        }

        private static void ThrowIfApiError(JsonElement root)
        {
            if (root.ValueKind != JsonValueKind.Object)
                throw new ScriptbloxApiException("ScriptBlox returned invalid JSON.");
            string message = ReadString(root, "message");
            if (!string.IsNullOrWhiteSpace(message))
                throw new ScriptbloxApiException(message);
        }

        private static ScriptbloxScript ParseScript(JsonElement entry)
        {
            if (entry.ValueKind != JsonValueKind.Object) return null;
            string id = ReadString(entry, "_id");
            if (string.IsNullOrWhiteSpace(id)) return null;
            bool universal = ReadBool(entry, "isUniversal");
            TryObject(entry, "game", out JsonElement game);
            string gameName = ReadString(game, "name");
            return new ScriptbloxScript
            {
                Id = id,
                Slug = ReadString(entry, "slug"),
                Title = NonEmpty(ReadString(entry, "title"), "Untitled script"),
                GameName = NonEmpty(gameName, universal ? "Universal" : "Unknown game"),
                GameId = ReadLongNullable(game, "gameId"),
                Features = ReadString(entry, "features"),
                Script = ReadString(entry, "script"),
                ImageUri = ResolveImage(ReadString(entry, "image"),
                    ReadString(game, "imageUrl")),
                IsVerified = ReadBool(entry, "verified"),
                IsPatched = ReadBool(entry, "isPatched"),
                IsUniversal = universal,
                RequiresKey = ReadBool(entry, "key"),
                Views = ReadInt(entry, "views"),
            };
        }

        private static Uri ResolveImage(string first, string fallback)
        {
            string value = NonEmpty(first, fallback);
            if (string.IsNullOrWhiteSpace(value)) return null;
            if (value.StartsWith("//", StringComparison.Ordinal)) value = "https:" + value;
            if (!Uri.TryCreate(value, UriKind.Absolute, out Uri uri))
                Uri.TryCreate(BaseUri, value, out uri);
            return uri != null && (uri.Scheme == Uri.UriSchemeHttps ||
                uri.Scheme == Uri.UriSchemeHttp) ? uri : null;
        }

        private static string NonEmpty(string value, string fallback)
        {
            return string.IsNullOrWhiteSpace(value) ? fallback : value;
        }

        private static bool TryObject(JsonElement parent, string name,
            out JsonElement value)
        {
            value = default;
            return parent.ValueKind == JsonValueKind.Object &&
                parent.TryGetProperty(name, out value) &&
                value.ValueKind == JsonValueKind.Object;
        }

        private static string ReadString(JsonElement parent, string name)
        {
            if (parent.ValueKind == JsonValueKind.Object &&
                parent.TryGetProperty(name, out JsonElement value) &&
                value.ValueKind == JsonValueKind.String)
                return value.GetString() ?? "";
            return "";
        }

        private static bool ReadBool(JsonElement parent, string name)
        {
            return parent.ValueKind == JsonValueKind.Object &&
                parent.TryGetProperty(name, out JsonElement value) &&
                value.ValueKind == JsonValueKind.True;
        }

        private static int ReadInt(JsonElement parent, string name)
        {
            return parent.ValueKind == JsonValueKind.Object &&
                parent.TryGetProperty(name, out JsonElement value) &&
                value.ValueKind == JsonValueKind.Number && value.TryGetInt32(out int result)
                    ? result : 0;
        }

        private static long? ReadLongNullable(JsonElement parent, string name)
        {
            return parent.ValueKind == JsonValueKind.Object &&
                parent.TryGetProperty(name, out JsonElement value) &&
                value.ValueKind == JsonValueKind.Number && value.TryGetInt64(out long result)
                    ? result : null;
        }
    }
}
