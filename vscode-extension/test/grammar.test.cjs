const { test, before } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const tm = require('vscode-textmate');
const onig = require('vscode-oniguruma');
const root = path.resolve(__dirname, '..');
const read = name => fs.readFileSync(path.join(root, name), 'utf8');
const json = name => JSON.parse(read(name));
let grammar;
before(async () => {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'));
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new tm.Registry({
    onigLib: Promise.resolve({ createOnigScanner: patterns => new onig.OnigScanner(patterns), createOnigString: text => new onig.OnigString(text) }),
    loadGrammar: async scope => scope === 'source.ordo' ? tm.parseRawGrammar(read('syntaxes/ordo.tmLanguage.json'), 'ordo.tmLanguage.json') : null
  });
  grammar = await registry.loadGrammar('source.ordo');
});
function scoped(text, expected, fragment = text) {
  const start = text.indexOf(fragment);
  assert.ok(start >= 0);
  const tokens = grammar.tokenizeLine(text).tokens;
  for (let offset = start; offset < start + fragment.length; offset++) {
    const token = tokens.find(t => t.startIndex <= offset && offset < t.endIndex);
    assert.ok(token?.scopes.includes(expected), `${JSON.stringify(text)} at ${offset}: expected ${expected}, got ${token?.scopes}`);
  }
}
test('all JSON parses and manifest contributions resolve', () => {
  for (const name of ['package.json', 'language-configuration.json', 'syntaxes/ordo.tmLanguage.json', 'themes/ordo-dark-theme.json']) assert.ok(json(name));
  const manifest = json('package.json');
  assert.equal(manifest.contributes.languages[0].id, 'ordo');
  assert.deepEqual(manifest.contributes.languages[0].extensions, ['.od']);
  for (const item of [...manifest.contributes.grammars, ...manifest.contributes.themes]) assert.ok(fs.existsSync(path.join(root, item.path)));
  assert.ok(fs.existsSync(path.join(root, manifest.contributes.languages[0].configuration)));
});
test('every required lexical token has the exact scope', () => {
  const groups = {
    'storage.type.primitive.ordo': 'u8 u16 u32 u64 i8 i16 i32 i64 f32 f64 bool str ptr void',
    'keyword.other.ordo': 'set print return call break continue',
    'variable.language.ordo': '_out',
    'support.function.hardware.ordo': 'pin_write pin_read sleep mem_read mem_write memory_write',
    'constant.language.ordo': 'on off true false null',
    'constant.numeric.ordo': '0x3FF44004 3.14 42 50ms 100ms 1s 10us 1.5s 1e3',
    'keyword.operator.ordo': '== != < > <= >= + - * / % && || !',
    'keyword.operator.assignment.ordo': ': =',
    'keyword.control.block.ordo': '[if] [else] [/if] [loop] [/loop] [while] [/while] [fn] [/fn] [out] [/out]',
    'variable.other.ordo': '$speed$ $cadence_speed$ $raw_pin$'
  };
  for (const [scope, words] of Object.entries(groups)) for (const word of words.split(' ')) scoped(word, scope);
  scoped('$speed$', 'punctuation.definition.variable.begin.ordo', '$');
  const tokens = grammar.tokenizeLine('$speed$').tokens;
  assert.ok(tokens.at(-1).scopes.includes('punctuation.definition.variable.end.ordo'));
});
test('comments, strings, escapes, and variables take lexical precedence', () => {
  scoped('// set $x$ pin_read 42 [if]', 'comment.line.double-slash.ordo');
  scoped('"// set [if] $x$ 42"', 'string.quoted.double.ordo');
  scoped('"escaped \\" quote"', 'constant.character.escape.ordo', '\\"');
  scoped('$set$', 'variable.other.ordo');
  scoped('pin_read 4 [out]', 'keyword.control.block.ordo', '[out]');
  scoped('pin_read 4 // [out]', 'comment.line.double-slash.ordo', '[out]');
  for (const text of ['setting', 'u128', 'pin_reader', '50msec', '0xZZ', 'foo42']) {
    assert.deepEqual(grammar.tokenizeLine(text).tokens[0].scopes, ['source.ordo'], text);
  }
});
test('example tokenizes completely, retaining block scopes on next-line out', () => {
  let stack = tm.INITIAL;
  const seen = new Set();
  for (const line of read('examples/example.od').split(/\r?\n/)) {
    const result = grammar.tokenizeLine(line, stack);
    stack = result.ruleStack;
    for (const token of result.tokens) for (const scope of token.scopes) seen.add(scope);
  }
  for (const scope of ['comment.line.double-slash.ordo', 'keyword.control.block.ordo', 'storage.type.primitive.ordo', 'support.function.hardware.ordo', 'constant.numeric.ordo', 'string.quoted.double.ordo']) assert.ok(seen.has(scope));
  assert.equal(stack.depth, 1, 'example must not leave an unterminated string');
});
test('tag indentation handles inline out, else, comments, and strings', () => {
  const config = json('language-configuration.json');
  const increase = new RegExp(config.indentationRules.increaseIndentPattern);
  const decrease = new RegExp(config.indentationRules.decreaseIndentPattern);
  for (const tag of ['if', 'else', 'loop', 'while', 'fn', 'out']) {
    assert.ok(increase.test(`  [${tag}]`));
    assert.ok(increase.test(`  [${tag}] // comment`));
  }
  assert.ok(increase.test('pin_read 4 [out]'));
  for (const line of ['[if] $enabled$ && true', '[while] $speed$ > 0', '[fn] blink : void', '[loop] 3']) assert.ok(increase.test(line), line);
  for (const tag of ['/if', 'else', '/loop', '/while', '/fn', '/out']) assert.ok(decrease.test(`    [${tag}]`));
  for (const line of ['// [if]', 'print "[if]"', 'print "//" // [out]', '[/if]', 'set $x$ : u8 = 1']) assert.ok(!increase.test(line), line);
  assert.equal(config.comments.lineComment, '//');
  assert.deepEqual(config.surroundingPairs, [['[', ']'], ['(', ')'], ['"', '"'], ['$', '$']]);
});
test('theme preserves requested exact palette', () => {
  const theme = json('themes/ordo-dark-theme.json');
  assert.equal(theme.colors['editor.background'], '#0D0F14');
  for (const [scope, color] of Object.entries({
    'keyword.control.block.ordo': '#8B5CF6', 'support.function.hardware.ordo': '#00E5FF',
    'variable.other.ordo': '#E2E8F0', 'punctuation.definition.variable.begin.ordo': '#38BDF8'
  })) assert.equal(theme.tokenColors.find(rule => rule.scope.includes(scope)).settings.foreground, color);
});
