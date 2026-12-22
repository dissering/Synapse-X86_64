#include "lua.h"
#include "lualib.h"
#include "Luau/Compiler.h"

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>

static std::string read_file(const char* path) {
    std::ifstream stream(path, std::ios::binary);
    if (!stream) {
        std::fprintf(stderr, "cannot open %s\n", path);
        std::exit(2);
    }
    std::ostringstream out;
    out << stream.rdbuf();
    return out.str();
}

static int run_source(lua_State* L, const std::string& source, const char* chunk, bool report) {
    Luau::CompileOptions options;
    options.optimizationLevel = 1;
    options.debugLevel = 1;
    std::string bytecode = Luau::compile(source, options);
    if (luau_load(L, chunk, bytecode.data(), bytecode.size(), 0) != 0) {
        std::fprintf(stderr, "load failed for %s: %s\n", chunk, lua_tostring(L, -1));
        lua_pop(L, 1);
        return 0;
    }
    int status = lua_pcall(L, 0, 0, 0);
    if (status != 0) {
        std::fprintf(stderr, "run failed for %s: %s\n", chunk, lua_tostring(L, -1));
        lua_pop(L, 1);
        return 0;
    }
    (void)report;
    return 1;
}

static int bridge_forward(lua_State* L) {
    int arguments = lua_gettop(L);
    lua_pushvalue(L, lua_upvalueindex(1));
    lua_insert(L, 1);
    int status = lua_pcall(L, arguments, LUA_MULTRET, 0);
    if (status != 0) {
        lua_error(L);
        return 0;
    }
    return lua_gettop(L);
}

static int newcclosure_native(lua_State* L) {
    int arguments = lua_gettop(L);
    if (arguments != 1 && arguments != 2) return 0;
    if (!lua_isfunction(L, 1)) return 0;
    const char* name = "newcclosure";
    if (arguments == 2 && lua_type(L, 2) == LUA_TSTRING) name = lua_tostring(L, 2);
    lua_pushvalue(L, 1);
    lua_pushcclosurek(L, bridge_forward, name, 1, nullptr);
    return 1;
}

static int iscclosure_native(lua_State* L) {
    int is_function = lua_isfunction(L, 1);
    int is_c = is_function && lua_iscfunction(L, 1);
    lua_pushboolean(L, is_c);
    return 1;
}

static int nups_native(lua_State* L) {
    int count = 0;
    if (lua_isfunction(L, 1)) {
        while (lua_getupvalue(L, 1, count + 1) != nullptr) {
            count++;
            lua_pop(L, 1);
        }
    }
    lua_pushinteger(L, count);
    return 1;
}

static int getgenv_native(lua_State* L) {
    lua_pushvalue(L, LUA_GLOBALSINDEX);
    return 1;
}

static int loadstring_native(lua_State* L) {
    if (lua_gettop(L) < 1 || lua_type(L, 1) != LUA_TSTRING) {
        lua_pushnil(L);
        lua_pushstring(L, "loadstring expects a source string");
        return 2;
    }
    size_t length = 0;
    const char* source = lua_tolstring(L, 1, &length);
    // Stock loadstring is luaL_optstring(L, 2, s): the source names the chunk
    // when no explicit name is given.
    const char* chunk = source;
    if (lua_gettop(L) >= 2 && lua_type(L, 2) == LUA_TSTRING) chunk = lua_tostring(L, 2);
    std::string bytecode;
    try {
        Luau::CompileOptions options;
        options.optimizationLevel = 1;
        options.debugLevel = 2;
        options.typeInfoLevel = 1;
        bytecode = Luau::compile(std::string(source, length), options);
    } catch (const std::exception& error) {
        lua_pushnil(L);
        lua_pushstring(L, error.what());
        return 2;
    }
    if (luau_load(L, chunk, bytecode.data(), bytecode.size(), 0) != 0) {
        std::string message = lua_tostring(L, -1) ? lua_tostring(L, -1) : "loadstring failed";
        lua_pop(L, 1);
        lua_pushnil(L);
        lua_pushstring(L, message.c_str());
        return 2;
    }
    return 1;
}

int main(int argc, char** argv) {
    if (argc < 3) {
        std::fprintf(stderr, "usage: harness <debug-wrapper.lua> <test.lua> [stock]\n");
        return 2;
    }
    lua_State* L = luaL_newstate();
    if (!L) return 2;
    luaL_openlibs(L);
    lua_pushcclosure(L, newcclosure_native, "newcclosure", 0);
    lua_setglobal(L, "newcclosure");
    lua_pushcclosure(L, iscclosure_native, "iscclosure", 0);
    lua_setglobal(L, "iscclosure");
    lua_pushcclosure(L, nups_native, "__synx_debug_nups", 0);
    lua_setglobal(L, "__synx_debug_nups");
    lua_pushcclosure(L, getgenv_native, "getgenv", 0);
    lua_setglobal(L, "getgenv");
    lua_pushcclosure(L, loadstring_native, "loadstring", 0);
    lua_setglobal(L, "loadstring");
    const char* bootstrap =
        "local raw_getfenv = getfenv\n"
        "__synx_getfenv_raw = raw_getfenv\n"
        "function _G.getreg() return {} end\n";
    if (!run_source(L, bootstrap, "harness_bootstrap", false)) return 2;
    bool stock = argc > 3 && std::string(argv[3]) == "stock";
    if (!stock) {
        if (!run_source(L, read_file(argv[1]), "elixir_debug_wrappers", false)) return 2;
    }
    lua_pushinteger(L, stock ? 1 : 0);
    lua_setglobal(L, "__HARNESS_WRAPPED");
    std::string test_chunk = std::string("@") + argv[2];
    for (char& c : test_chunk) if (c == '\\') c = '/';
    if (!run_source(L, read_file(argv[2]), test_chunk.c_str(), false)) return 2;
    lua_close(L);
    return 0;
}
