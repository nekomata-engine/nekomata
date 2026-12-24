// HTML templating. `html` escapes every value it's given, except the output
// of another `html` or `raw`, so text from the manual or a community item
// can't become markup by accident.

class Safe {
  constructor(text) {
    this.text = text;
  }
  toString() {
    return this.text;
  }
}

export const raw = (text) => new Safe(String(text));

export function escape(text) {
  return String(text)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function value(v) {
  if (v === undefined || v === null || v === false) return "";
  if (Array.isArray(v)) return v.map(value).join("");
  return v instanceof Safe ? v.text : escape(v);
}

export function html(strings, ...values) {
  return raw(strings.reduce((out, s, i) => out + value(values[i - 1]) + s));
}
