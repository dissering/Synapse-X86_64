#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if synapse_x_lib::run_mcp_if_requested() {
        return;
    }
    synapse_x_lib::run();
}
