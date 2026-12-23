--!strict
-- Strict type-check contract for the executor's api.d.lua definitions
-- (materialized from synapse-x-type-definitions into .build/generated-definitions).
local encrypted: string = syn.crypt.encrypt("data", "key")
local decrypted: string = syn.crypt.decrypt(encrypted, "key")
local digest: string = syn.crypt.hash("data", "key")
local hexText: string = syn.crypt.hex.encode("data")
local hexPlain: string = syn.crypt.hex.decode(hexText)
local urlText: string = syn.crypt.url.encode("a b")
local urlPlain: string = syn.crypt.url.decode(urlText)
local key: string = syn.crypt.derive.key(32, "master", "context")
local passwordKey: string = syn.crypt.derive.password(32, "password", "0123456789abcdef", "interactive")
local userCipher: string = syn.crypt.user.encrypt("data", "WindowsAccount", nil)
local userPlain: string = syn.crypt.user.decrypt(userCipher, nil)
local sealPublic, sealSecret = syn.crypt.seal.keygen()
local sealed: string = syn.crypt.seal.encrypt("data", sealPublic)
local unsealed: string = syn.crypt.seal.decrypt(sealed, sealPublic, sealSecret)
local signPublic, signSecret = syn.crypt.sign.keygen()
local signed: string = syn.crypt.sign.create("data", signSecret)
local opened: string = syn.crypt.sign.open(signed, signPublic)
local detached: string = syn.crypt.sign.detached.create("data", signSecret)
local verified: boolean = syn.crypt.sign.detached.verify("data", detached, signPublic)
local ok: boolean = syn.is_beta()
local identity: number = syn.get_thread_identity()
local trampolineOk, trampolineValue = syn.trampoline_call(function(...): ...any
    return ...
end, {}, { identity = 2 }, "value")
local secure: string = syn.create_secure_function("return 1")
local objects: { any } = getgc(true)
local response = request({ Url = "https://example.com" })
local body: string? = response.Body
local name, version = identifyexecutor()
local fakeScript: any = nil
local callbackResult: any = syn.secure_call(function(): any
    return true
end, { Script = fakeScript, LineNumber = 1 })
local list: { string } = listfiles("workspace")
local exists: boolean = isfile("workspace/test.lua")
local decompiled: string = decompile(fakeScript)
local bytecode: string = getscriptbytecode(fakeScript)
local hasNative: boolean = synx.has("decompile")
local maxValue: number = math.max(1, 2, 3)
print(decrypted, digest, hexPlain, urlPlain, key, passwordKey, userPlain, unsealed, opened, verified,
    ok, identity, trampolineOk, trampolineValue, secure, objects, body, name, version, callbackResult,
    list, exists, decompiled, bytecode, hasNative, maxValue)
