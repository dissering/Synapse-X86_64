// Native bindings grouped as flat submodules.
pub(crate) mod actor;
pub(crate) mod aliases;
pub(crate) mod asset;
pub(crate) mod bit;
pub(crate) mod cache;
pub(crate) mod callback;
pub(crate) mod click;
pub(crate) mod closure;
pub(crate) mod codec;
pub(crate) mod console;
pub(crate) mod crypto;
pub(crate) mod debug;
pub(crate) mod decompiler;
pub(crate) mod deferred;
pub(crate) mod dialog_item;
pub(crate) mod drawing;
pub(crate) mod extensions;
pub(crate) mod fflag;
pub(crate) mod fpscap;
pub(crate) mod fs;
pub(crate) mod function_hash;
pub(crate) mod gc;
pub(crate) mod hidden;
pub(crate) mod hook;
pub(crate) mod hook_layers;
pub(crate) mod http;
pub(crate) mod hui;
pub(crate) mod identity;
pub(crate) mod interaction;
pub(crate) mod loadedmodules;
pub(crate) mod metamethod;
pub(crate) mod memory;
pub(crate) mod metamethod_guard;
pub(crate) mod metatable;
pub(crate) mod misc;
pub(crate) mod namecall;
pub(crate) mod network_owner;
pub(crate) mod os;
pub(crate) mod paint;
pub(crate) mod prelude;
pub(crate) mod newcclosure;
pub(crate) mod origin;
pub(crate) mod proto_hook;
pub(crate) mod proto_hook_env;
pub(crate) mod proto_proxy_core;
pub(crate) mod reflection;
pub(crate) mod regex;
pub(crate) mod replication;
pub(crate) mod run_on_thread;
pub(crate) mod saveinstance;
pub(crate) mod saveinstance_xml;
pub(crate) mod scan;
pub(crate) mod script_bytecode;
pub(crate) mod script_scan;
pub(crate) mod signal;
pub(crate) mod signal_family;
pub(crate) mod signal_info;
pub(crate) mod support;
pub(crate) mod syn_namespace;
pub(crate) mod teleport;
pub(crate) mod websocket;
pub(crate) mod window;
pub(crate) mod zstd_codec;

/// WinHTTP reports its failures through GetLastError, but its codes have no
/// entry in the OS message table. Formatting them with std::io::Error prints
/// "FormatMessageW() returned error 317" instead of the reason, so map the
/// documented codes ourselves and fall back to the bare number.
pub(crate) fn winhttp_error(code: u32) -> String {
    let text = match code {
        12001 => "buffer too small",
        12002 => "timeout",
        12005 => "invalid URL",
        12006 => "unreachable",
        12007 => "name not resolved",
        12019 => "operation cancelled",
        12029 => "cannot connect",
        12030 => "connection error",
        12031 => "connection reset",
        12152 => "invalid response",
        12175 => "certificate error",
        _ => return format!("WinHTTP error {code}"),
    };
    format!("WinHTTP error {code}: {text}")
}

pub(crate) fn last_winhttp_error() -> String {
    // raw_os_error only reads the code; it never goes through FormatMessageW.
    winhttp_error(std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32)
}

#[cfg(test)]
mod tests {
    use super::winhttp_error;

    #[test]
    fn winhttp_errors_are_mapped_without_os_formatting() {
        assert_eq!(winhttp_error(12002), "WinHTTP error 12002: timeout");
        assert_eq!(winhttp_error(12029), "WinHTTP error 12029: cannot connect");
        assert_eq!(winhttp_error(12175), "WinHTTP error 12175: certificate error");
        assert_eq!(winhttp_error(12345), "WinHTTP error 12345");
        for code in [12001u32, 12002, 12005, 12006, 12007, 12019, 12029, 12030, 12031, 12152, 12175, 99999] {
            let message = winhttp_error(code);
            assert!(message.contains(&code.to_string()), "{message}");
            assert!(!message.contains("FormatMessageW"), "{message}");
        }
    }
}
