// Records what a JavaScript engine computes, so that js-math can be checked against it bit by bit.
//
//   Node:     node tools/record.js out.jsonl        (a number after it multiplies the inputs)
//   Browser:  open tools/record.html and save the file
//   Compare:  cargo run --release --example check -- out.jsonl
//
// Every double is written as the 16 hex digits of its bit pattern: {"f":"exp","a":["3ff0000000000000"],"r":"4005bf0a8b145769"}.
// The inputs are special values plus a fixed pseudo-random set per function, so every host gets the same ones.
const recordMath = (function (scale) {
  const dv = new DataView(new ArrayBuffer(8));
  const hx = function (x) { dv.setFloat64(0, x); return ('00000000' + dv.getUint32(0).toString(16)).slice(-8) + ('00000000' + dv.getUint32(4).toString(16)).slice(-8); };
  const fromBits = function (hi, lo) { dv.setUint32(0, hi >>> 0); dv.setUint32(4, lo >>> 0); return dv.getFloat64(0); };
  let s0 = 0x9e3779b9 | 0, s1 = 0x243f6a88 | 0, s2 = 0xb7e15162 | 0, s3 = 0x13198a2e | 0;   // xorshift128 (32-bit lanes)
  const u32 = function () { let t = s3; const s = s0; s3 = s2; s2 = s1; s1 = s; t ^= t << 11; t ^= t >>> 8; s0 = t ^ s ^ (s >>> 19); return s0 >>> 0; };
  const uni = function () { return (u32() * 4294967296 + u32()) / 18446744073709551616; };   // [0, 1)
  const rng = function (lo, hi) { return lo + (hi - lo) * uni(); };
  const anyBits = function (eLo, eHi) { const e = eLo + (u32() % (eHi - eLo + 1)); return fromBits(((u32() & 0x80000000) | (e << 20) | (u32() & 0xfffff)) >>> 0, u32()); };
  const SPEC = [0, -0, 1, -1, 0.5, -0.5, 2, -2, 3, 10, 0.1, 1e-300, -1e-300, 5e-324, -5e-324, 2.2250738585072014e-308, 1.7976931348623157e308,
    -1.7976931348623157e308, Infinity, -Infinity, NaN, Math.PI, Math.PI / 2, Math.PI / 4, -Math.PI, 2 * Math.PI, Math.E, Math.LN2, 709.782712893384,
    709.7827128933841, -745.1332191019411, -745.1332191019412, 1e10, 1e15, 1e22, 1e300, 0.9999999999999999, 1.0000000000000002, 2 ** 52, 2 ** 53, 2 ** 31,
    -(2 ** 31), 2 ** 32, 4.5, 2.5, -2.5, 0.49999999999999994, 1e-7, 123.456, 1e21, 1e-6];
  const out = [];
  const one = function (name, f, inputs) { for (const x of inputs) out.push('{"f":"' + name + '","a":["' + hx(x) + '"],"r":"' + hx(f(x)) + '"}'); };
  const two = function (name, f, pairs) { for (const p of pairs) out.push('{"f":"' + name + '","a":["' + hx(p[0]) + '","' + hx(p[1]) + '"],"r":"' + hx(f(p[0], p[1])) + '"}'); };
  const gen = function (n, g) { const a = SPEC.slice(); for (let i = 0; i < n; i++) a.push(g(i)); return a; };
  scale = scale || 1;
  const N = 4000 * scale;
  const mixed = function (i) { const k = i % 4; return k === 0 ? rng(-10, 10) : k === 1 ? rng(-1000, 1000) : k === 2 ? anyBits(900, 1150) : anyBits(1, 2046); };
  one('exp', Math.exp, gen(N, function (i) { return (i % 3) ? rng(-750, 710) : rng(-2, 2); }));
  one('log', Math.log, gen(N, function (i) { return (i % 3) ? anyBits(0, 2046) : rng(0, 4); }));
  one('log2', Math.log2, gen(N, function (i) { return (i % 2) ? anyBits(0, 2046) : rng(0, 4); }));
  one('log10', Math.log10, gen(N, function (i) { return (i % 2) ? anyBits(0, 2046) : rng(0, 4); }));
  one('log1p', Math.log1p, gen(N, function (i) { return (i % 2) ? rng(-1, 4) : anyBits(900, 1100); }));
  one('expm1', Math.expm1, gen(N, function (i) { return (i % 2) ? rng(-40, 710) : rng(-1, 1); }));
  one('sin', Math.sin, gen(N, function (i) { return (i % 3 === 0) ? rng(-7, 7) : (i % 3 === 1) ? rng(-1e6, 1e6) : mixed(i); }));
  one('cos', Math.cos, gen(N, function (i) { return (i % 3 === 0) ? rng(-7, 7) : (i % 3 === 1) ? rng(-1e6, 1e6) : mixed(i); }));
  one('tan', Math.tan, gen(N, function (i) { return (i % 2) ? rng(-7, 7) : mixed(i); }));
  one('atan', Math.atan, gen(N, mixed));
  one('asin', Math.asin, gen(N, function () { return rng(-1, 1); }));
  one('acos', Math.acos, gen(N, function () { return rng(-1, 1); }));
  one('sinh', Math.sinh, gen(N, function () { return rng(-720, 720); }));
  one('cosh', Math.cosh, gen(N, function () { return rng(-720, 720); }));
  one('tanh', Math.tanh, gen(N, function () { return rng(-30, 30); }));
  one('cbrt', Math.cbrt, gen(N, mixed));
  one('sqrt', Math.sqrt, gen(N, function (i) { return anyBits(0, 2046); }));
  one('round', Math.round, gen(N, function (i) { return (i % 3 === 0) ? Math.floor(rng(-1e4, 1e4)) + 0.5 : (i % 3 === 1) ? rng(-1e6, 1e6) : mixed(i); }));
  one('fround', Math.fround, gen(N, mixed));
  one('floor', Math.floor, gen(1000, mixed)); one('ceil', Math.ceil, gen(1000, mixed)); one('trunc', Math.trunc, gen(1000, mixed));
  one('toint32', function (x) { return x | 0; }, gen(N, function (i) { return (i % 2) ? rng(-1e10, 1e10) : mixed(i); }));
  one('touint32', function (x) { return x >>> 0; }, gen(N, function (i) { return (i % 2) ? rng(-1e10, 1e10) : mixed(i); }));
  const pp = [];
  for (const a of SPEC) for (const b of [0, -0, 1, -1, 2, 0.5, -0.5, 3, -2, 1.5, 10, Infinity, -Infinity, NaN, 1e-300]) pp.push([a, b]);
  for (let i = 0; i < N; i++) {
    const k = i % 5;
    if (k === 0) pp.push([rng(0, 100), rng(-10, 10)]);
    else if (k === 1) pp.push([rng(0, 2), rng(-300, 300)]);
    else if (k === 2) pp.push([rng(-50, 50), Math.floor(rng(-20, 20))]);
    else if (k === 3) pp.push([rng(0, 1), rng(0, 8)]);
    else pp.push([anyBits(0, 2046), rng(-4, 4)]);
  }
  two('pow', Math.pow, pp);
  two('powop', function (a, b) { return a ** b; }, pp.slice(0, 2000));
  const ap = [];
  for (const a of SPEC) for (const b of [0, -0, 1, -1, Infinity, -Infinity, NaN, 1e-300]) ap.push([a, b]);
  for (let i = 0; i < N; i++) ap.push((i % 2) ? [rng(-10, 10), rng(-10, 10)] : [mixed(i), mixed(i + 1)]);
  two('atan2', Math.atan2, ap);
  two('hypot2', function (a, b) { return Math.hypot(a, b); }, ap);
  two('imul', function (a, b) { return Math.imul(a, b); }, ap.slice(0, 3000).map(function (p, i) { return (i % 2) ? [rng(-5e9, 5e9), rng(-5e9, 5e9)] : p; }));
  two('fmod', function (a, b) { return a % b; }, ap);
  // hypot with 3 arguments
  for (let i = 0; i < 2000; i++) {
    const a = (i % 2) ? rng(-100, 100) : mixed(i), b = (i % 3) ? rng(-100, 100) : mixed(i + 1), c = rng(-100, 100);
    out.push('{"f":"hypot3","a":["' + hx(a) + '","' + hx(b) + '","' + hx(c) + '"],"r":"' + hx(Math.hypot(a, b, c)) + '"}');
  }
  // number -> string (String(x)) and toFixed(d)
  const strs = gen(3000, function (i) { return (i % 4 === 0) ? rng(-1e6, 1e6) : (i % 4 === 1) ? anyBits(900, 1200) : (i % 4 === 2) ? Math.round(rng(-1e6, 1e6)) / 100 : mixed(i); });
  for (const x of strs) out.push('{"f":"tostring","a":["' + hx(x) + '"],"s":' + JSON.stringify(String(x)) + '}');
  for (const x of strs.slice(0, 2500).concat([0.5, 1.5, 2.5, 1.005, 0.125, 0.375, 1.45, 8.345, 1e21, -1e-7, 0.000001, 123.456789])) {
    if (!(Math.abs(x) < 1e21) && x === x && isFinite(x)) continue;
    for (const d of [0, 1, 2, 3, 6]) out.push('{"f":"tofixed","a":["' + hx(x) + '"],"d":' + d + ',"s":' + JSON.stringify(x.toFixed(d)) + '}');
  }
  // sort: V8's Array.prototype.sort order under (a) a consistent comparator with ties (stability) and (b) an inconsistent comparator
  // driven by a counter-based sequence (so the Rust port must make the same comparisons in the same order)
  const sortCase = function (n, mode, seed) {
    const a = []; for (let i = 0; i < n; i++) a.push({k: (u32() % Math.max(1, (n >> 1))) | 0, id: i});
    let calls = 0;
    const seq = function () { let h = Math.imul(seed ^ calls, 0x9e3779b1); h ^= h >>> 15; h = Math.imul(h, 0x85ebca6b); h ^= h >>> 13; return h; };
    const cmp = mode === 'cons' ? function (x, y) { calls++; return x.k - y.k; }
      : mode === 'nan' ? function (x, y) { calls++; return (calls % 7 === 0) ? NaN : x.k - y.k; }
      : function (x, y) { const h = seq(); calls++; return (h % 3) - 1; };
    const b = a.slice().sort(cmp);
    out.push('{"f":"sort","mode":"' + mode + '","n":' + n + ',"seed":' + seed + ',"keys":' + JSON.stringify(a.map(function (o) { return o.k; })) +
             ',"order":' + JSON.stringify(b.map(function (o) { return o.id; })) + ',"calls":' + calls + '}');
  };
  for (const n of [0, 1, 2, 3, 5, 8, 16, 22, 31, 32, 33, 50, 64, 65, 100, 257, 1000, 3000]) for (const mode of ['cons', 'nan', 'rand']) sortCase(n, mode, n * 7 + 3);
  // Appended later (keep new functions at the end: the inputs above depend on the generator's state).
  one('acosh', Math.acosh, gen(N, function (i) { return (i % 3 === 0) ? rng(1, 4) : (i % 3 === 1) ? 1 + Math.abs(anyBits(970, 1022)) : Math.abs(anyBits(1023, 2046)); }));
  one('asinh', Math.asinh, gen(N, function (i) { return (i % 2) ? rng(-5, 5) : anyBits(980, 1100); }));
  one('atanh', Math.atanh, gen(N, function (i) { return (i % 2) ? rng(-1, 1) : anyBits(980, 1022); }));
  one('sign', Math.sign, gen(200, mixed)); one('abs', Math.abs, gen(200, mixed));
  one('clz32', Math.clz32, gen(1000, function (i) { return (i % 2) ? rng(-1e10, 1e10) : mixed(i); }));
  if (Math.f16round) {
    one('f16round', Math.f16round, gen(N, function (i) { return anyBits(990, 1040); }));
    const ties = [65504, 65519.99999999999, 65520, -65520, 2 ** -24, 2 ** -25, 2 ** -25 * (1 + 2 ** -52), 3 * 2 ** -25, 2 ** -14, 2 ** -14 - 2 ** -25];
    for (let i = 0; i < 1000; i++) { const s = 2 ** (Math.floor(rng(-14, 16)) - 11); ties.push((2048 + (u32() % 2048)) * s); }
    one('f16round', Math.f16round, ties);
  }
  two('max', function (a, b) { return Math.max(a, b); }, ap.slice(0, 800)); two('min', function (a, b) { return Math.min(a, b); }, ap.slice(0, 800));
  // number <-> text, typed array sort, sumPrecise
  const q = function (s) { return JSON.stringify(s).replace(/[\u007f-\uffff]/g, function (c) { return '\\u' + ('0000' + c.charCodeAt(0).toString(16)).slice(-4); }); };
  const text = function (name, x, d, s) { out.push('{"f":"' + name + '","a":["' + hx(x) + '"],"d":' + d + ',"s":' + q(s) + '}'); };
  const short = function () { return Math.floor(rng(-1e5, 1e5)) / [1, 2, 4, 8, 16, 32, 64, 1000][u32() % 8]; };   // many exact ties
  const nums = gen(1500 * scale, function (i) { return (i % 3 === 0) ? short() : mixed(i); });
  for (const x of nums) {
    text('toexponential', x, -1, x.toExponential());
    for (const d of [0, 1 + u32() % 20, u32() % 101]) text('toexponential', x, d, x.toExponential(d));
    for (const d of [1, 1 + u32() % 21, 1 + u32() % 100]) text('toprecision', x, d, x.toPrecision(d));
    for (const d of [2, 16, 36, 3 + u32() % 33]) text('toradix', x, d, x.toString(d));
  }
  const strings = ['', ' ', '0', '-0', '+0', '.', '-', '+', '.5', '5.', '-.5e1', '+.5', '1e', '1e+', '1e5', '1E-5', '1e5x', '1.2.3', '0x', '0xg', '0x1F', '0X1f ', '-0x10', '0b101',
    '0b12', '0o17', '0O8', '017', '08', '1_000', 'Infinity', '-Infinity', '+Infinity', 'Infinityx', 'infinity', 'INF', 'NaN', 'e5', '1e400', '-1e400', '1e-400', '--1', '+-1', '0x1p3', '0.0000001',
    '\u00a01\u00a0', '\ufeff2', '\u20283\u2029', '\u3000\u16804', '\u180e5', '\t\n\v\f\r 6 \t\n\v\f\r', '7\u0000', '\u0661', '9007199254740993', '9007199254740992.5', '9007199254740993.00000000000000000000001',
    '2.4703282292062327e-324', '2.4703282292062328e-324', '1.7976931348623158e308', '1.7976931348623159e308', '2.2250738585072011e-308', '0x20000000000001', '0x20000000000003', '0x200000000000010000000000001',
    '0x' + 'f'.repeat(256), '0x' + 'f'.repeat(255), '0x' + 'f'.repeat(300), '1' + '0'.repeat(308), '1' + '0'.repeat(309), '0'.repeat(400) + '12', '9'.repeat(400), '0.' + '0'.repeat(400) + '1', 'zz', '-zz', '0z', 'x', '12abc', '\ud8001'];
  for (let i = 0; i < 2500 * scale; i++) {
    const x = (i % 3 === 0) ? short() : mixed(i); let s;
    switch (i % 10) {
      case 0: s = String(x); break;
      case 1: s = x.toExponential(u32() % 30); break;
      case 2: s = x.toPrecision(1 + u32() % 40); break;
      case 3: s = '0x' + Math.abs(x).toString(16).slice(0, 1 + u32() % 40); break;
      case 4: s = '0b1' + u32().toString(2) + u32().toString(2) + '0'.repeat(u32() % 5); break;
      case 5: s = '0o1' + u32().toString(8) + u32().toString(8) + u32().toString(8).slice(0, u32() % 9); break;
      case 6: { const b = BigInt(u32()) * 4294967296n + BigInt(u32()); const k = BigInt(1 + u32() % 40); s = ((((b >> 11n) * 2n) | (1n << 54n) | 1n) << k).toString(); } break;   // halfway between two doubles
      case 7: { const a = uni() + 1; s = (a + 2 ** -52).toFixed(52) + ['', '5', '50001', '49999'][u32() % 4]; } break;
      case 8: s = u32().toString() + u32().toString() + ['', '.', '.5', 'e3', 'px', '.e2', 'e-'][u32() % 7]; break;
      default: s = u32().toString(36) + u32().toString(36) + u32().toString(36);
    }
    if (i % 7 === 0) s = ' ' + s + '\n'; if (i % 11 === 0) s = '-' + s; if (i % 13 === 0) s += 'z';
    strings.push(s);
  }
  for (const s of strings) {
    out.push('{"f":"number","s":' + q(s) + ',"r":"' + hx(Number(s)) + '"}');
    out.push('{"f":"parsefloat","s":' + q(s) + ',"r":"' + hx(parseFloat(s)) + '"}');
    for (const d of [0, 10, 16, 36, 2 + u32() % 35, [1, 37, -2][u32() % 3]]) out.push('{"f":"parseint","s":' + q(s) + ',"d":' + d + ',"r":"' + hx(parseInt(s, d)) + '"}');
  }
  const list = function (a) { return '[' + Array.from(a, function (x) { return '"' + hx(x) + '"'; }).join(',') + ']'; };
  for (let i = 0; i < 100 * scale; i++) {
    const a = new Float64Array(i < 20 ? i : u32() % 200); for (let k = 0; k < a.length; k++) a[k] = (u32() % 4 === 0) ? SPEC[u32() % SPEC.length] : mixed(k);
    out.push('{"f":"typedsort","a":' + list(a) + ',"o":' + list(a.slice().sort()) + '}');
  }
  for (const n of [0, 1, 2, 3, 4, 5, 7, 8, 16, 33, 100, 257, 1000]) for (const mode of ['cons', 'nan', 'rand']) for (let r = 0; r < scale; r++) {
    const keys = []; for (let i = 0; i < n; i++) keys.push(u32() % Math.max(1, n >> 1));
    const seed = n * 11 + 5 + r; let calls = 0;
    const seq = function () { let h = Math.imul(seed ^ calls, 0x9e3779b1); h ^= h >>> 15; h = Math.imul(h, 0x85ebca6b); h ^= h >>> 13; return h; };
    const cmp = function (x, y) { const d = Math.floor(x / 4096) - Math.floor(y / 4096); const h = seq(); calls++; return mode === 'cons' ? d : mode === 'nan' ? ((calls % 7 === 0) ? NaN : d) : (h % 3) - 1; };
    const b = Float64Array.from(keys, function (k, i) { return k * 4096 + i; }).sort(cmp);
    out.push('{"f":"typedsortby","mode":"' + mode + '","n":' + n + ',"seed":' + seed + ',"keys":' + JSON.stringify(keys) + ',"order":' + JSON.stringify(Array.from(b, function (x) { return x % 4096; })) + ',"calls":' + calls + '}');
  }
  if (Math.sumPrecise) {
    const sum = function (a) { out.push('{"f":"sumprecise","a":' + list(a) + ',"r":"' + hx(Math.sumPrecise(a)) + '"}'); };
    const MAX = 1.7976931348623157e308, HALF = 2 ** 970;   // HALF is half an ulp of MAX
    for (const a of [[], [-0], [-0, -0], [0, -0], [1, -1], [-0, 1, -1], [Infinity], [Infinity, -Infinity], [-Infinity, 1], [NaN, 1], [NaN, Infinity], [MAX, MAX], [MAX, MAX, -MAX], [MAX, HALF], [MAX, HALF, -5e-324], [-MAX, -HALF],
      [5e-324, 5e-324], [1, 2 ** -53], [1, 2 ** -53, 5e-324], [1, 2 ** -53, -5e-324], [1 + 2 ** -52, 2 ** -53], [0.1, 0.2, 0.3], [1e308, 1e308, 0.1, 0.1, 1e30, 0.1, -1e30, -1e308, -1e308], [2 ** -1022, -5e-324], [2 ** 53, 1, 1]]) sum(a);
    for (let i = 0; i < 1500 * scale; i++) {
      const a = []; const n = 1 + u32() % (i % 50 === 0 ? 300 : 12); for (let k = 0; k < n; k++) a.push(i % 3 === 0 ? mixed(k) : i % 3 === 1 ? short() : anyBits(0, 120));
      if (i % 4 === 0) for (let k = n - 1; k > 0; k--) a.push(-a[k] + (i % 8 === 0 ? 0 : a[k] * 2 ** -52));   // cancellation
      sum(a);
    }
  }
  // the smallest numbers, where f(x) is about x and the products inside underflow
  const tiny = []; for (let e = 0; e < 16; e++) for (let i = 0; i < 12 * scale; i++) tiny.push(fromBits(((u32() & 0x80000000) | (e << 20) | (i % 3 ? u32() & 0xfffff : 0xfffff)) >>> 0, i % 3 ? u32() : 0xffffffff - (i >> 1)));
  for (const f of ['sin', 'tan', 'asin', 'atan', 'sinh', 'tanh', 'asinh', 'atanh', 'expm1', 'log1p', 'cbrt']) one(f, Math[f], tiny);
  // hypot with any number of arguments
  for (let i = 0; i < 1500 * scale; i++) {
    const n = i % 50 === 0 ? 0 : i % 8 === 7 ? 1 + u32() % 40 : 1 + i % 8; const a = [];
    for (let k = 0; k < n; k++) a.push(i % 3 ? rng(-100, 100) : u32() % 3 ? mixed(k) : SPEC[u32() % SPEC.length]);
    out.push('{"f":"hypot","a":' + list(a) + ',"r":"' + hx(Math.hypot.apply(null, a)) + '"}');
  }
  // typed array sort with several different NaNs: they are equal, so their order shows the algorithm. Written and read
  // as integers, because a NaN may lose its bits as a JavaScript number.
  const nanSort = function (wide, values, isNaNAt) {
    const n = values.length, f = wide ? new Float64Array(n) : new Float32Array(n), b = new Uint32Array(f.buffer);
    for (let i = 0; i < n; i++) {
      const top = (u32() % 2 ? 0x80000000 : 0) + (wide ? 0x7ff80000 : 0x7fc00000);
      if (!isNaNAt(i)) f[i] = values[i]; else if (wide) { b[2 * i] = i + 1; b[2 * i + 1] = top; } else b[i] = top + i + 1;
    }
    const hex = function (x) { return ('00000000' + x.toString(16)).slice(-8); };
    const bitsOf = function () { const a = []; for (let i = 0; i < n; i++) a.push('"' + (wide ? hex(b[2 * i + 1]) + hex(b[2 * i]) : hex(b[i])) + '"'); return '[' + a.join(',') + ']'; };
    const before = bitsOf(); f.sort();
    out.push('{"f":"' + (wide ? 'typedsort' : 'typedsortf32') + '","a":' + before + ',"o":' + bitsOf() + '}');
  };
  // two orders that drive std::sort of Microsoft's STL and of libc++ into their heap sort
  const killers = ['0,6,10,16,22,26,32,38,42,48,54,58,1,64,7,11,17,98,23,27,33,96,39,43,49,94,55,59,92,90,88,86,84,95,89,97,87,93,2,8,12,24,18,28,40,34,44,56,50,60,3,77,9,52,13,78,71,19,85,72,25,62,29,76,65,35,100,81,41,73,45,74,79,51,83,4,57,14,61,20,75,30,66,36,82,46,80,5,15,21,31,37,47,53,63,69,70,67,68,91', '0,2,4,177,6,13,9,175,176,11,78,14,173,174,16,18,20,170,171,172,22,24,26,167,168,169,28,30,32,164,165,166,34,36,38,161,162,163,40,42,44,158,159,160,46,48,50,155,156,157,52,54,56,152,153,154,58,60,62,149,150,151,64,66,68,146,147,148,70,72,74,143,144,145,76,139,141,142,200,196,197,195,194,193,192,191,190,189,188,187,186,185,184,183,182,181,180,179,178,3,1,5,7,10,12,15,19,17,21,25,23,27,31,29,33,37,35,39,43,41,45,49,47,51,55,53,57,61,59,63,67,65,69,73,71,75,140,198,138,137,136,135,134,133,132,131,130,129,128,127,126,125,124,123,122,121,120,119,118,117,116,115,114,113,112,111,110,109,108,107,106,105,104,103,102,101,100,99,98,97,96,95,94,93,92,91,90,89,88,87,86,85,84,83,82,81,80,79,8,77'].map(function (s) { return s.split(',').map(Number); });
  for (const wide of [true, false]) {
    for (let i = 0; i < 250 * scale; i++) {
      const n = i < 60 ? i : 2 + u32() % (i % 25 === 0 ? 1200 : 200), percent = [2, 10, 50, 90, 100][u32() % 5], kind = u32() % 5; const a = [], nan = [];
      for (let k = 0; k < n; k++) { nan.push(u32() % 100 < percent); a.push(kind === 0 ? k : kind === 1 ? -k : kind === 2 ? u32() % 5 : kind === 3 ? (u32() % 2 ? 0 : -0) : rng(-100, 100)); }
      nanSort(wide, a, function (k) { return nan[k]; });
    }
    for (const a of killers) for (const part of [0.1, 0.3, 0.5, 0.8]) nanSort(wide, a, function (k) { return a[k] >= a.length * (1 - part); });
  }
  // sort again, now with a hash of which elements were compared in which order
  for (const typed of [false, true]) for (const mode of ['cons', 'nan', 'rand']) for (let i = 0; i < 40 * scale; i++) {
    const n = i % 20 === 19 ? 2000 : u32() % 200, shape = i % 4, seed = u32() % 100000; const keys = [];
    for (let k = 0; k < n; k++) keys.push(shape === 0 ? u32() % Math.max(1, n >> 1) : shape === 1 ? k >> 3 : shape === 2 ? (n - k) >> 2 : k % 40 < 30 ? k : u32() % n);
    let calls = 0, trace = 0;
    const seq = function () { let h = Math.imul(seed ^ calls, 0x9e3779b1); h ^= h >>> 15; h = Math.imul(h, 0x85ebca6b); h ^= h >>> 13; return h; };
    const cmp = function (x, y) {
      trace = Math.imul(trace ^ ((x % 8192) * 8192 + y % 8192), 0x01000193) ^ (trace >>> 15);
      const d = Math.floor(x / 8192) - Math.floor(y / 8192), h = seq(); calls++;
      return mode === 'cons' ? d : mode === 'nan' ? ((calls % 7 === 0) ? NaN : d) : (h % 3) - 1;
    };
    const values = keys.map(function (k, i) { return k * 8192 + i; });
    const b = (typed ? Float64Array.from(values) : values).sort(cmp);
    out.push('{"f":"' + (typed ? 'typedsortby' : 'sort') + '","mode":"' + mode + '","n":' + n + ',"seed":' + seed + ',"keys":' + JSON.stringify(keys) +
             ',"order":' + JSON.stringify(Array.from(b, function (x) { return x % 8192; })) + ',"calls":' + calls + ',"trace":' + trace + '}');
  }
  return out.join('\n');
});

if (typeof process !== 'undefined' && process.versions && process.versions.node) {
  const meta = {host: 'node', node: process.version, v8: process.versions.v8, platform: process.platform, arch: process.arch};
  require('fs').writeFileSync(process.argv[2] || 'out.jsonl', JSON.stringify({$meta: meta}) + '\n' + recordMath(Number(process.argv[3])) + '\n');
}
