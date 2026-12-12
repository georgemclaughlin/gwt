import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
import {decode, requestText, display} from '../docs/playground/model.mjs';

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
