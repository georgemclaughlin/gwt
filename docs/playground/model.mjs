// Keep numeric tokens intact on the way into Rust. Reject an invalid JSON fragment
// before inserting it into the envelope, so it cannot add sibling properties.
export function requestText(example, draft, input) {
  JSON.parse(input);
  const bundle = source => ({entry:'policy.gwt', modules:{'policy.gwt':source}});
  const envelope = JSON.stringify({
    domain:example.domain, bundle:bundle(draft), baseline:bundle(example.original), request:example.request,
    limits:{execution:{steps:100000, evidenceBytes:1048576, textBytes:1048576}, callDepth:64}
  });
  return envelope.slice(0,-1) + ',"input":' + input + '}';
}

export function decode(text) {
  return JSON.parse(text, (_, value, context) => {
    if (typeof value !== 'number' || Number.isSafeInteger(value)) return value;
    if (!context?.source) throw new Error('Use a browser with exact JSON number support for this input.');
    return BigInt(context.source);
  });
}

export function display(value, indent = 0) {
  return JSON.stringify(value, (_, item) => typeof item === 'bigint' ? JSON.rawJSON(item.toString()) : item, indent);
}

// Align exact source lines, including indentation. Bound both the alignment
// table and the number of DOM rows when someone pastes a large document.
export function sourceDiff(original, draft) {
  if (original === draft) return [];
  const lines = text => text ? text.split('\n') : [];
  const a = lines(original), b = lines(draft);
  if (a.length + b.length > 3000) return null;
  const lengths = Array.from({length:a.length+1}, () => new Uint16Array(b.length+1));
  for (let i = a.length-1; i >= 0; i--) {
    for (let j = b.length-1; j >= 0; j--) {
      lengths[i][j] = a[i] === b[j] ? 1 + lengths[i+1][j+1] :
        Math.max(lengths[i+1][j],lengths[i][j+1]);
    }
  }
  const rows = [];
  let i = 0, j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      rows.push({kind:'same',old:i+1,line:j+1,text:a[i]});
      i++;
      j++;
    } else if (j === b.length || (i < a.length && lengths[i+1][j] >= lengths[i][j+1])) {
      rows.push({kind:'removed',old:i+1,line:null,text:a[i++]});
    } else {
      rows.push({kind:'added',old:null,line:j+1,text:b[j++]});
    }
  }
  return rows;
}
