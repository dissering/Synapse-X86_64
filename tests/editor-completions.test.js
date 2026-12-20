'use strict';

const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const editorPath = path.join(__dirname, '..', 'ui', 'synapse-x', 'Synapse X', 'Resources', 'editor.html');
const html = fs.readFileSync(editorPath, 'utf8');

function extractBlock(startMarker, endMarker) {
    const pattern = new RegExp(startMarker + '\\r?\\n([\\s\\S]*?)\\r?\\n\\s*' + endMarker);
    const match = pattern.exec(html);
    assert.ok(match, `missing marker block: ${startMarker}`);
    return match[1];
}

const apiBlock = extractBlock('// BEGIN SYNAPSE API COMPLETIONS', '// END SYNAPSE API COMPLETIONS');
const engineBlock = extractBlock('// BEGIN SYNAPSE COMPLETION ENGINE', '// END SYNAPSE COMPLETION ENGINE');

const context = { console, editor: {}, luaUFunctions: undefined };
vm.createContext(context);
vm.runInContext(apiBlock, context);
vm.runInContext(engineBlock, context);

const functions = context.luaUFunctions;
assert.ok(Array.isArray(functions), 'luaUFunctions must be an array');
assert.ok(functions.length >= 650, `expected a complete API table, got ${functions.length} entries`);

const seen = new Set();
for (const fn of functions) {
    assert.ok(fn.label && typeof fn.label === 'string', 'entry missing label');
    assert.ok(!seen.has(fn.label), `duplicate completion label: ${fn.label}`);
    seen.add(fn.label);
    if (fn.kind === 'function') {
        assert.ok(Array.isArray(fn.params), `function ${fn.label} is missing params`);
    }
}

const labelsFor = prefix => Array.from(context.synapseCompletionsFor(functions, prefix, ''), fn => fn.label);

const synCrypt = labelsFor('syn.crypt.');
assert.ok(synCrypt.length > 15, 'syn.crypt. should return direct crypt members');
assert.ok(synCrypt.every(label => label.startsWith('syn.crypt.')), 'syn.crypt. leaked unrelated labels');
assert.ok(synCrypt.every(label => !label.slice('syn.crypt.'.length).includes('.')), 'syn.crypt. leaked nested members');
assert.ok(synCrypt.includes('syn.crypt.encrypt'));
assert.ok(synCrypt.includes('syn.crypt.user'));
assert.ok(!synCrypt.includes('syn.crypt.user.encrypt'));

const promptMembers = labelsFor('syn.crypt.user.prompt.');
assert.deepStrictEqual(promptMembers, [
    'syn.crypt.user.prompt.decrypt',
    'syn.crypt.user.prompt.encrypt',
    'syn.crypt.user.prompt.sign',
    'syn.crypt.user.prompt.verify',
]);

const synSec = labelsFor('syn.sec');
assert.ok(synSec.includes('syn.secure_call'));
assert.ok(synSec.includes('syn.secrun'));
assert.ok(synSec.every(label => label.startsWith('syn.sec')));

const synTop = labelsFor('syn');
assert.ok(synTop.includes('syn'));
assert.ok(synTop.includes('syn.crypt'));
assert.ok(!synTop.includes('syn.crypt.encrypt'));
assert.ok(!synTop.includes('syn.crypt.user.encrypt'));

const globals = labelsFor('');
assert.ok(globals.includes('getgenv'));
assert.ok(globals.includes('syn'));
assert.ok(!globals.includes('syn.crypt.encrypt'));

const encryptFn = functions.find(fn => fn.label === 'syn.crypt.encrypt');
assert.ok(encryptFn, 'syn.crypt.encrypt missing');
assert.deepStrictEqual(Array.from(encryptFn.params), ['data', 'key', 'additional_data?']);
assert.strictEqual(
    context.synapseSnippet(encryptFn),
    'syn.crypt.encrypt(${1:data}, ${2:key}, ${3:additional_data})',
);
assert.ok(
    context.synapseDoc(encryptFn).startsWith('Signature: syn.crypt.encrypt(data, key, additional_data?)'),
    'doc tooltip should include the signature',
);

const noArgsFn = functions.find(fn => fn.label === 'getgenv');
assert.strictEqual(context.synapseSnippet(noArgsFn), 'getgenv()');

const namespaceEntry = functions.find(fn => fn.label === 'syn.crypt.user');
assert.strictEqual(context.synapseSnippet(namespaceEntry), null);

let received = null;
context.customCompleter.getCompletions(
    null,
    { getLine: () => 'local result = syn.crypt.' },
    { row: 0, column: 25 },
    'syn.crypt.',
    (error, items) => {
        assert.strictEqual(error, null);
        received = items;
    },
);
received = received ? Array.from(received) : received;
assert.ok(Array.isArray(received) && received.length > 15, 'completer returned no syn.crypt members');
assert.ok(received.every(item => item.caption.startsWith('syn.crypt.')));
assert.ok(received.every(item => item.caption.slice('syn.crypt.'.length).indexOf('.') < 0));
const encryptItem = received.find(item => item.caption === 'syn.crypt.encrypt');
assert.ok(encryptItem.snippet.includes('${1:data}'), 'completion should include a signature snippet');
assert.ok(encryptItem.docText.includes('Signature: syn.crypt.encrypt(data, key, additional_data?)'));

console.log(`ok   editor_completions (${functions.length} labels, context/snippet checks passed)`);
