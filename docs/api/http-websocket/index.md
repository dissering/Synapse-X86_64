---
title: "HTTP and WebSocket"
---

# HTTP and WebSocket

Outbound network access: HTTP(S) requests through WinHTTP and client
WebSocket connections. Both yield, so run them from a script thread that can
wait, and expect errors to be raised for a failed socket connect or an
unreachable host.

## Reference

### HTTP and sockets

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `request` | `request(options: {Url: string, Method?: string, Headers?: {[string]: string}, Cookies?: {[string]: string}, Body?: string}): {Success: boolean, StatusCode: number, StatusMessage: string?, Headers?: table, Cookies?: table, Body?: string}` | HTTP(S) request through WinHTTP; yields, and a bare URL string is accepted. Aliases: `http_request`, `http.request`. | existing |
| `WebSocket.connect` | `WebSocket.connect(url: string): WebSocket` | Opens a WebSocket; yields and raises on failure. Alias: `websocket`. | existing |

`WebSocket` methods: `socket:Send(message: string, isBinary?: boolean)`,
`socket:Close()`, `socket.OnMessage:Connect(callback(message, isBinary))`,
`socket.OnClose:Connect(callback())`.

## Examples

### HTTP with request

`request` yields until the response arrives.

```lua
-- request yields until the response arrives; a bare URL string also works.
local response = request({
    Url = "https://httpbin.org/json",
    Method = "GET",
    Headers = { ["User-Agent"] = "Synapse-X example" },
})
print(response.Success, response.StatusCode)
if response.Body then print(#response.Body) end

local posted = http_request({
    Url = "https://httpbin.org/post",
    Method = "POST",
    Headers = { ["Content-Type"] = "application/json" },
    Body = '{"hello":"synapse"}',
})
print(posted.StatusCode)
```

## Notes

`request` also answers to `http_request` and `http.request`, and accepts a bare
URL string. `WebSocket.connect` answers to `websocket`. A socket's methods and
events are listed under the reference table.
