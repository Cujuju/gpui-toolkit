// Run with Node 24+ and the pinned SolidJS checkout as the first argument.
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import { writeFileSync } from 'node:fs';
process.env.TZ = 'UTC';
const now = Date.UTC(2026, 2, 7, 12);
Date.now = () => now;
registerHooks({resolve(s, c, next) { return next(s.replace(/\.js$/, '.ts'), c); }});
const e = await import(pathToFileURL(resolve(process.argv[2], 'packages/pattern-workshop/src/engine.ts')));
const cases = [];
function add(value, ...samples) {
  const {re, intent, check} = e.prepareText(value);
  const checks = samples.map(text => {
    const {match, reason, alert} = check(text, now);
    return {text, reason, alert, groups: match && [...match].map(s => s == null ? null : Array.from({length:s.length}, (_,i)=>s.charCodeAt(i))), ranges: e.matchRanges(re, text, 10)};
  });
  cases.push({value, regex: re.toString(), ...e.captures(re), intent, checks});
}
function saved(pattern, ...texts) {
  add({pattern: 'stale', spec: null, workshop: pattern}, ...texts);
}
const presets = e.templates.map((title, i) => {
  const p = e.preset(i);
  saved(p.pattern, ...p.examples.map(([text]) => text));
  return {title, ...p};
});
const samples = {
  letters:'abc', decimal:'3.14', signed:'-2.75', percent:'12.3 %', thousands:'4,000',
  currency:'INR', money:'EUR 1,200.50', date:'2026-03-09', localdate:'3/7/2026',
  written:'March 7, 2026', time12:'1:15 pm', time24:'23:01:59', duration:'25 mins',
  zone:'UTC+10:30', email:'x@site.net', domain:'example.io', url:'https://example.com',
  ip:'127.0.0.1', path:'/hello?a=1', mention:'<@12345678901234567>', channel:'<#12345678901234567>',
  role:'<@&12345678901234567>', invite:'discord.gg/orbit', emote:'<:hey:12345678901234567>',
  timestamp:'<t:12345:R>', version:'v1.2.3-beta', commit:'abcd1234', issue:'#42',
  order:'ORD-14', sku:'ABC-55', uuid:'ec05a89c-4d73-4a3b-b2d1-f49292c20bb1', tracking:'123456789012',
  quoted:'“hi”', brackets:'(hi)', hashtag:'#漢字', multi:'line one\nline two'
};
for (const kind of Object.keys(e.catalog)) {
  saved(e.workshop([{...e.block('a'), cap:'first'}, {...e.block('x',kind,' '), ref:'first', inner:[e.block('x')]}]),
    'a x', 'a A', 'a 123', 'a $99', 'a 👩🏽‍💻', 'a 文字', ...(samples[kind] ? ['a '+samples[kind]] : []));
  if (!cases.at(-1).checks.some(c => !c.reason)) throw Error('Missing positive case for '+kind);
}
for (const link of Object.keys(e.links)) {
  saved(e.workshop([e.block('a'), {...e.block('b','fixed',' '), link}]), 'a b','b a','a\nb','a 2 b','ab','a,b');
}
for (const [body,flags,template,...texts] of [
  ['(?<=#)(?<key>\\p{L}+)(?=!)','du','{key} {1} {match}','😀#日本!', '#Über!'],
  ['^(?<word>.+?) \\k<word>$','imu','{word}', 'One ONE','A\n🌙 🌙'],
  ['(?<!no )(a)(b)?\\1(?!!)','','{2}:{1}', 'no aa','aba','aa','aa!'],
  ['(?<=([ab]+)([bc]+))$','u','{1}/{2}','abc'],
  ['(Hello) (world)','','{2} · {1} · {match}','Hello world','hello world'],
  ['[\\p{L}&&\\p{ASCII}]+','v','','👋AβB'],
  ['(?:|x)','u','','🚀x'],
  ['^a.b$','s','','a\nb'],
  ['a/b\nc','mi','','a/B\nc'],
  ['(?<name>\\d+)|([a-z]+)','i','{name}/{2}','42','yes']
]) saved({...e.workshop(), manual:{body,flags}, template}, ...texts);
for (const pattern of ['/sale/', '/sale/gy','C++, x/y, 1.7.2','/./u','/./','/a*/','/a*/u']) {
  add({pattern, spec:null}, 'SALE sale', '😀', 'x/y C++ 1.7.2', '😀a');
}
for (const spec of [
  {anyOf:['gb*open*now','a/b'], allOf:['key*o*d'], noneOf:['sold out']},
  {allOf:['v?', 'group buy']}, {anyOf:['art'],wholeWords:false,matchCase:true}
]) add({pattern:'stale', spec:{...e.EMPTY_PATTERN_SPEC,...spec}},
  'keyboard GBopenNow','a/b\nkeyboard sold out', 'v2 Group   Buy', 'start Art', 'keyboard a/b');
const root = e.workshop([e.block('Orbit')]);
saved(JSON.parse(JSON.stringify({...root, amount:NaN, days:NaN})), "Orbit 5");
for (const filter of ['above','below','date','meaning','fuzzy']) saved({...root,filter},
  'Orbit -1,500.99','Orbit 150','Orbit restok','Orbit 2026-03-14','Orbit 2026-02-30','restock');
saved({...root,other:'test\nmatch',require:'now',exclude:'gone'}, 'test Orbit match now','now Orbit test match gone');
saved({...root,other:'test\nmatch',combine:'any',whole:true}, 'test','Orbit','match');
for (const context of ['before','notBefore','after','notAfter']) {
  saved(e.workshop([{...e.block('A'),context,guard:'#',repeat:'many',from:2,to:3,lazy:true}]),
    'AA#', '#AAA', '#a', 'AA');
}
saved({...root, filter:'fuzzy', term:'日本語'}, 'Orbit 日本', 'Orbit 東京');
saved({...root, filter:'above', amount:2, field:'price', manual:{body:'(?<price>[+-]?[0-9,.]+)? USD',flags:'i'},
  template:'{match} = {price} ({1})'}, '34 3 USD','-2 USD',' USD','1,250.50 USD');
const detected = e.detect([e.block('☎ foo+1@test.net $99 2026-12-19 12:35 #32 🇨🇦 👩🏽‍💻 <@12345678901234567> 127.0.0.1')]);
const casesJson = cases.map(c => JSON.stringify(c)).join(',\n');
writeFileSync(new URL('oracle.json', import.meta.url),
  '{"now":'+now+',"presets":'+JSON.stringify(presets)+',"detected":'+JSON.stringify(detected)+',"cases":[\n'+casesJson+'\n]}\n');
console.log(cases.length, 'patterns,', cases.flatMap(c => c.checks).length, 'checks');
