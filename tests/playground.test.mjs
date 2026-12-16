import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import {decode, requestText, display, sourceDiff} from '../docs/playground/model.mjs';

const asset = file => readFileSync(new URL('../docs/playground/' + file, import.meta.url));
const examples = JSON.parse(asset('examples.json'));
const wasm = asset('engine.wasm');
async function run(example, draft = example.draft, input = example.input) {
  let output;
  const self = {postMessage: data => { output = data; }};
  runInNewContext(asset('worker.mjs').toString(), {self, WebAssembly, TextEncoder, TextDecoder});
  await self.onmessage({data:{wasm, request:requestText(example,draft,input)}});
  assert.ok(output.text, output.error);
  return decode(output.text);
}

test('the shipped worker compares the two native policies and runs their scenarios', async () => {
  const engine = JSON.parse(asset('../demo/build.json')).engine.engine;
  for (const [example, count, total] of [[examples.delivery,2,10],[examples.refunds,1,50]]) {
    const result = await run(example);
    assert.deepEqual(result.engine, engine);
    assert.ok(result.validation.ok);
    assert.ok(result.validation.results.length > 0);
    assert.equal(result.comparison.changedRegions, count);
    assert.equal(result.comparison.regionsCompared, total);
    assert.ok(result.execution.events.some(e => e.operation === 'branch'));
    assert.notDeepEqual(result.execution.result, result.baseline.result);
  }
});

test('edited source, rejected inputs and malformed policies remain distinct', async () => {
  const e = examples.refunds;
  const early = await run(e,e.draft.replace('<= 45','<= 44'));
  assert.equal(early.execution.result.decision,'deny');
  assert.ok(early.validation.results.some(row => !row.ok));
  assert.equal((await run(e,'PROGRAM incomplete\nBROKEN')).phase, 'check');
  const rejected = await run(e,e.draft,e.input.replace('45','-1'));
  assert.equal(rejected.execution.diagnostic.code, 'assertion_failed');
  assert.throws(() => requestText(e,e.draft,'{},"request":"other"'));
  assert.equal(display(decode('9007199254740993')), '9007199254740993');
});

test('volume discount compares the fixed order domain independently of the edited request', async () => {
  const e = examples.pricing;
  const result = await run(e);
  assert.ok(result.validation.ok);
  assert.equal(result.baseline.result.quote.total,'36');
  assert.equal(result.execution.result.quote.total,'34');
  assert.equal(result.comparison.regionsCompared,88);
  assert.equal(result.comparison.changedRegions,12);
  const edited = await run(e,e.draft.replace('>= 20.0','>= 20.01'));
  assert.equal(edited.execution.result.quote.total,'36');
  assert.equal(edited.comparison.changedRegions,10);
  assert.ok(edited.validation.results.some(row => !row.ok));
  const outside = await run(e,e.draft,'{"order":{"member":true,"quantity":4,"unit_price":"25"}}');
  assert.equal(outside.execution.result.quote.total,'85');
  assert.deepEqual(outside.comparison,result.comparison);
  const invalid = await run({...e,domain:{}});
  assert.equal(invalid.comparison.ok,false);
  assert.equal(invalid.execution.result.quote.total,'34');
});

test('source diffs preserve both documents and their exact line positions', () => {
  for (const [original,draft] of [
    ['a\nb\nc','a\nx\nc'], ['a\nb\na\n','a\na\n'], ['', 'first'], ['last',''],
    ['a\n','a'], ['  a',' a'], ['a\nb','z\na\nb\nc'],
    ...Object.values(examples).map(e => [e.original,e.draft])
  ]) {
    const rows = sourceDiff(original,draft);
    for (const [key,text] of [['old',original],['line',draft]]) {
      const side = rows.filter(r => r[key] !== null);
      assert.equal(side.map(r => r.text).join('\n'), text);
      assert.ok(side.every((r,i) => r[key] === i+1));
    }
  }
  assert.deepEqual(sourceDiff('same','same'),[]);
  assert.equal(sourceDiff('a','x\n'.repeat(3000)),null);
  assert.deepEqual(sourceDiff('a\nb','a\nc').map(r => r.kind),['same','removed','added']);
});
