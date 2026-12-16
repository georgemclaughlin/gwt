import {createPreview} from './preview.mjs';
import {decode, display, requestText, sourceDiff} from './model.mjs';

const $ = id => document.getElementById(id);
const source = $('source');
const input = $('input');
const drafts = new Map();
const choices = {
  delivery: {
    hint: 'Try changing 1500 to 1000 in the draft. Which scenarios fail?',
    line: 'weight_grams <=',
    presets: {
      '1,001 g': {parcel:{weight_grams:1001,member:false}},
      'Member': {parcel:{weight_grams:1501,member:true}},
      'Manual': {parcel:{weight_grams:5001,member:false}},
      'Zero weight': {parcel:{weight_grams:0,member:false}}
    }
  },
  pricing: {
    hint: 'Change the unit price threshold from 20.0 to 20.01. Which orders lose the 15% discount?',
    line: 'order.quantity >= 2',
    presets: {
      'At threshold': {order:{unit_price:'20.00',quantity:2,member:true}},
      'One cent below': {order:{unit_price:'19.99',quantity:2,member:true}},
      'Nonmember': {order:{unit_price:'20.00',quantity:2,member:false}},
      'Zero quantity': {order:{unit_price:'20.00',quantity:0,member:true}}
    }
  },
  refunds: {
    hint: 'Try changing 45 to 44 in the draft. Who loses a refund?',
    line: 'facts.defective and',
    presets: {
      'Day 45': {facts:{days:45,defective:true,proof:{kind:'receipt',verified:true}}},
      'Day 46': {facts:{days:46,defective:true,proof:{kind:'receipt',verified:true}}},
      'No receipt': {facts:{days:15,defective:true}}
    }
  }
};
let examples, host, active, state, example;
function node(parent, tag, text, className = '') {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = text;
  parent.append(el);
  return el;
}
function action(parent, label, fn, className) {
  const button = node(parent, 'button', label, className);
  button.onclick = fn;
}
function status(message, error = false) {
  $('status').textContent = message;
  $('status').classList.toggle('error', error);
}
function invalidate() {
  active?.abort();
  active = null;
  $('results').hidden = true;
  $('change').textContent = '';
  $('run').disabled = false;
  $('stop').hidden = true;
  status('Edits pending. Run again to update the results.');
}
function position() {
  const line = source.value.slice(0, source.selectionStart).split('\n').length;
  $('position').textContent = (source.readOnly ? 'Original · read only' : 'Draft · editable') + ' · Line ' + line;
}
function gutter() {
  const count = source.value.split('\n').length;
  $('lines').textContent = Array.from({length:count}, (_, i) => i+1).join('\n');
  $('lines').scrollTop = source.scrollTop;
  position();
}
function sourceMode(mode) {
  for (const id of ['original','draft','diff']) $(id).setAttribute('aria-pressed', String(id === mode));
  $('comparison').hidden = mode !== 'diff';
  $('editor').hidden = mode === 'diff';
}

function showDiff() {
  sourceMode('diff');
  const rows = sourceDiff(example.original,state.draft);
  const panel = $('changes');
  panel.replaceChildren();
  panel.scrollTop = 0;
  $('all-lines').disabled = !rows?.length;
  $('counts').replaceChildren();
  $('position').textContent = '';
  if (!rows?.length) {
    node(panel,'p',rows ? 'Original and draft are identical.' :
      'Diff is limited to 3,000 combined lines. You can still edit and run the draft.');
    return;
  }
  $('position').textContent = 'Select − for original or + for draft';
  for (const kind of ['added','removed']) {
    const count = rows.filter(row => row.kind === kind).length;
    node($('counts'),'span',count + ' ' + kind,kind);
  }
  let skipped = 0;
  function gap() {
    if (skipped) node(panel,'div',skipped + ' unchanged line' + (skipped === 1 ? '' : 's'),'gap');
    skipped = 0;
  }
  for (const [index,row] of rows.entries()) {
    if (!$('all-lines').checked && rows.slice(Math.max(0,index-2),index+3).every(r => r.kind === 'same')) {
      skipped++;
      continue;
    }
    gap();
    const removed = row.kind === 'removed';
    const changed = row.kind !== 'same';
    const el = node(panel,changed ? 'button' : 'div','','diff-line ' + row.kind);
    node(el,'span',row.old ?? '');
    node(el,'span',row.line ?? '');
    node(el,'b',changed ? (removed ? '−' : '+') : '');
    node(el,'code',row.text);
    if (changed) {
      const line = removed ? row.old : row.line;
      const label = (removed ? 'Open original' : 'Edit draft') + ' line ' + line;
      el.title = label;
      el.setAttribute('aria-label',label + ' · ' + row.text);
      el.onclick = () => view(removed,line);
    }
  }
  gap();
}

function view(original, line) {
  sourceMode(original ? 'original' : 'draft');
  source.readOnly = original;
  source.setAttribute('aria-label', original ? 'Original policy source' : 'Draft policy source');
  const text = original ? example.original : state.draft;
  if (source.value !== text) source.value = text;
  const rows = source.value.split('\n');
  const index = line ? line-1 : Math.max(0, rows.findIndex(row => row.includes(choices[$('policy').value].line)));
  const start = rows.slice(0,index).reduce((n,row) => n+row.length+1,0);
  if (line) source.focus();
  source.setSelectionRange(start, start + (line ? rows[index]?.length || 0 : 0));
  source.scrollTop = Math.max(0,(index - (line ? 3 : 8)) * 22);
  source.scrollLeft = 0;
  gutter();
}
function selectPolicy(reset = false) {
  const key = $('policy').value;
  example = examples[key];
  if (reset || !drafts.has(key)) drafts.set(key, {
    draft:example.draft, input:display(decode(example.input),2)
  });
  state = drafts.get(key);
  input.value = state.input;
  $('hint').textContent = choices[key].hint;
  $('request').textContent = example.request;
  $('scope').hidden = !example.domain;
  $('presets').replaceChildren();
  for (const [label, value] of Object.entries(choices[key].presets)) {
    action($('presets'), label, () => replay(value));
  }
  if ($('comparison').hidden) view(false);
  else showDiff();
  run();
}
function replay(value) {
  input.value = state.input = display(value,2);
  run();
}
function diagnostic(error) {
  return (error?.span ? 'Line ' + error.span.line + ' · ' : '') + (error?.message || 'Request failed');
}
function outcome(result) {
  return result.ok ? display(result.result,2) : diagnostic(result.diagnostic);
}
function renderTrace(execution) {
  const trace = $('trace');
  trace.replaceChildren();
  const rows = state.draft.split('\n');
  const events = execution.events.filter(e => ['branch','set','return','assert'].includes(e.operation));
  for (const {operation,span,value} of events.slice(0,100)) {
    const label = operation === 'branch' ? (value.selected ? 'yes' : 'no') :
      operation === 'assert' ? (value ? 'passed' : 'failed') : '';
    action(trace, 'L' + span.line + '  ' + rows[span.line-1]?.trim() + (label ? ' → ' + label : ''),
      () => view(false,span.line), 'step');
  }
  if (!events.length) node(trace,'p','No decision steps recorded for this input.');
  if (events.length > 100) node(trace,'p','Showing the first 100 decision steps.');
}
function renderValidation(validation) {
  const results = validation.results;
  const passed = results.filter(row => row.ok).length;
  $('test-count').textContent = results.length ? passed + ' of ' + results.length + ' scenarios passed' : 'No scenarios run';
  $('tests').open = !validation.ok;
  const list = $('scenarios');
  list.replaceChildren();
  for (const phase of [validation.check, validation.format, validation.scenarios]) {
    if (phase.status === 'failed') node(list,'p',phase.reason || diagnostic(phase.diagnostic),'error');
  }
  for (const row of results) {
    node(list,'p',(row.ok ? '✓ ' : 'Failed · ') + row.name, row.ok ? '' : 'error');
    if (row.diagnostic) node(list,'p',diagnostic(row.diagnostic),'error');
  }
}
function condition(axis) {
  if ('equals' in axis) return axis.field + ' = ' + display(axis.equals);
  return (axis.min == null ? '' : axis.min + ' ≤ ') + axis.field + (axis.max == null ? '' : ' ≤ ' + axis.max);
}
function renderRegions(report) {
  const regions = $('regions');
  regions.replaceChildren();
  if (!report.ok) {
    $('coverage').textContent = example.domain ? 'Bounded comparison unavailable' : 'Full comparison unavailable';
    node(regions,'p',diagnostic(report.diagnostic),'error');
    return;
  }
  $('coverage').textContent = report.changedRegions + ' of ' + report.regionsCompared + (example.domain ? ' bounded inputs changed' : ' input regions changed');
  if (!report.changes.length) node(regions,'p','All compared outcomes agree.');
  for (const change of report.changes) {
    const item = node(regions,'article','');
    node(item,'p',change.where.map(condition).join(' · '));
    node(item,'pre',display(change.baseline) + ' → ' + display(change.candidate));
    change.witnesses.forEach((value,i) => action(item,'Try input ' + (i+1),() => replay(value)));
  }
}
function render(result) {
  if (result.kind === 'gwt.browser-error') {
    status(result.message || diagnostic(result.diagnostic),true);
    if (result.diagnostic?.span) view(false,result.diagnostic.span.line);
    return;
  }
  const {baseline,execution,validation,comparison} = result;
  $('before').textContent = outcome(baseline);
  $('after').textContent = outcome(execution);
  $('change').textContent = !baseline.ok || !execution.ok ? 'Request error' :
    outcome(baseline) === outcome(execution) ? 'Unchanged' : 'Changed';
  renderTrace(execution);
  renderValidation(validation);
  renderRegions(comparison);
  $('results').hidden = false;
  status(validation.ok ? '' : 'Check the draft validation results below.', !validation.ok);
}
async function run() {
  invalidate();
  const controller = active = new AbortController();
  $('run').disabled = true;
  $('stop').hidden = false;
  status('Running both policies and checking scenarios…');
  try {
    const request = requestText(example,state.draft,state.input);
    const result = await host.run(request,{signal:controller.signal});
    if (active === controller) render(decode(result));
  } catch (error) {
    if (active === controller) status((error instanceof SyntaxError ? 'Check the input JSON. ' : '') + error.message,true);
  } finally {
    if (active === controller) {
      active = null;
      $('stop').hidden = true;
      $('run').disabled = false;
    }
  }
}
async function load(path) {
  const response = await fetch(new URL(path,import.meta.url));
  if (!response.ok) throw new Error('Could not load ' + path);
  return response;
}
try {
  const [data, wasm] = await Promise.all([load('examples.json'),load('engine.wasm')]);
  examples = await data.json();
  host = await createPreview(await wasm.arrayBuffer());
  for (const id of ['policy','source','input','run','reset']) $(id).disabled = false;
  const selected = new URLSearchParams(location.search).get('policy');
  if (Object.hasOwn(choices, selected)) $('policy').value = selected;
  $('policy').onchange = () => selectPolicy();
  $('reset').onclick = () => selectPolicy(true);
  $('diff').disabled = false;
  $('diff').onclick = showDiff;
  $('all-lines').onchange = showDiff;
  $('original').onclick = () => view(true);
  $('draft').onclick = () => view(false);
  $('run').onclick = run;
  $('stop').onclick = () => { invalidate(); status('Run cancelled.'); };
  source.oninput = () => { state.draft = source.value; gutter(); invalidate(); };
  source.onscroll = () => { $('lines').scrollTop = source.scrollTop; };
  source.onkeyup = source.onclick = position;
  input.oninput = () => { state.input = input.value; invalidate(); };
  document.addEventListener('keydown', event => {
    if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); run(); }
  });
  selectPolicy();
} catch (error) {
  $('hint').textContent = 'The playground needs JavaScript and WebAssembly over HTTP or HTTPS.';
  status(error.message,true);
}
