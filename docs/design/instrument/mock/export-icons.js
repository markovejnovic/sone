// Writes every icon in mock.js as a standalone one-colour SVG (for GPUI svg() + text_color).
// usage: node export-icons.js ../icons
const fs = require('fs'), path = require('path'), vm = require('vm');
const out = process.argv[2] || '../icons';
const stub = {getElementById: () => null, querySelector: () => null, body: {}};
const ctx = {location: {search: ''}, document: stub, URLSearchParams, Math, console};
vm.createContext(ctx);
vm.runInContext(fs.readFileSync(path.join(__dirname, 'mock.js'), 'utf8') + '\nthis.__I = I;', ctx);
delete ctx.__I.plus; delete ctx.__I.minus;
ctx.__I.stop = `<rect x="5.6" y="5.6" width="8.8" height="8.8" rx="1.6" fill="currentColor"/>`;
fs.mkdirSync(out, {recursive: true});
for (const [name, body] of Object.entries(ctx.__I)) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20" viewBox="0 0 20 20" color="#000000">${body}</svg>\n`;
  fs.writeFileSync(path.join(out, name + '.svg'), svg);
}
console.log(Object.keys(ctx.__I).join(' '));
