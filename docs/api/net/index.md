# Net

Volt documents a `net` namespace for low-level packet access, plus a RakNet
page for inspecting, blocking and sending game packets. **Synapse X does not
provide either in this build.**

## Reference

| Name (Volt surface) | Synapse X |
| --- | --- |
| `net.is_available` | not available |
| `net.send` | not available |
| `net.receive` | not available |
| `ChannelId:GetEnumItems` | not available |
| RakNet packet tools | not available |

There is no `net` table or RakNet binding here. The closest real surface is
HTTP and WebSocket ([HTTP and WebSocket](../http-websocket/index.md)) for
outbound traffic.
