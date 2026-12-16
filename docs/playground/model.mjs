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
