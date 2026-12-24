// The program's name in the launcher's texts: SolverOMSI, except in texts about openOMSI itself.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = readFileSync(new URL('../ui/js/i18n.js', import.meta.url), 'utf8');
const rust = readFileSync(new URL('../../crates/omsi-cfg/src/brand.rs', import.meta.url), 'utf8');
const pattern = source.match(/const ABOUT_OPENOMSI = \/(.+)\/;/)[1];
const branded = new Function(`${source.match(/const ABOUT_OPENOMSI = .+;/)[0]}\n${source.match(/export const (branded = .+;)/)[1].replace(/^/, 'return ').replace('branded = ', '')}`)();

test('texts show SolverOMSI, translated or not', () => {
  assert.equal(branded('Welcome to openOMSI', 'Witaj w openOMSI'), 'Witaj w SolverOMSI');
  assert.equal(branded('openOMSI {version} is available', 'openOMSI {version} is available'), 'SolverOMSI {version} is available');
});

test('openOMSI itself and file names keep their name', () => {
  assert.equal(branded('Run by openOMSI', 'Prowadzony przez openOMSI'), 'Prowadzony przez openOMSI');
  assert.equal(branded('into openOMSI/OMSI 2', 'into openOMSI/OMSI 2'), 'into openOMSI/OMSI 2');
});

test('the game keeps the same texts (omsi-cfg brand.rs)', () => {
  const list = [...rust.match(/const ABOUT_UPSTREAM[^[]*\[[^\]]*\] = \[([^\]]*)\]/)[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(list, pattern.split('|'));
});
