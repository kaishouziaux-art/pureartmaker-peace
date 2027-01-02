// node outils/apercu.js <dossier> <image.png> : refait dans Chromium ce que l'exemple « apercu » a noté.
const { chromium } = require('playwright'), fs = require('fs'), path = require('path');
const [, , d, sortie] = process.argv;
(async () => {
  const l = JSON.parse(fs.readFileSync(path.join(d, 'image.json')));
  const f = {}; for (const q of l) if (q.f) f[q.f] = fs.readFileSync(path.join(d, q.f + '.bin')).toString(q.q == 'prog' ? 'utf8' : 'base64');
  const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] }), p = await b.newPage();
  p.on('console', m => console.log(m.text()));
  const url = await p.evaluate(([l, f]) => {
    const fin = l[l.length - 1], c = document.createElement('canvas'); c.width = fin.l; c.height = fin.h;
    const g = c.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false, alpha: false }), oct = s => Uint8Array.from(atob(s), x => x.charCodeAt(0));
    const E = `#version 300 es
precision highp float; precision highp int;
#define arctan atan
#define saturate(x) clamp(x,0.0,1.0)
#define tex0(p,l) textureLod(t0,p,l)
#define tex1(p,l) textureLod(t1,p,l)
#define tex2(p,l) textureLod(t2,p,l)
#define tex3(p,l) textureLod(t3,p,l)
#define tex4(p,l) textureLod(t4,p,l)
uniform vec4 u[64]; uniform sampler2D t0,t1,t2,t3,t4;\n`;
    const V = `#version 300 es
precision highp float; uniform vec4 u[64]; uniform float plein, retourne;
layout(location=0) in vec4 r; layout(location=1) in vec4 a; layout(location=2) in vec4 b; layout(location=3) in vec4 c; layout(location=4) in vec4 d;
out vec2 vp, vq; flat out vec4 vr, va, vb, vc, vd;
void main() { int i = gl_VertexID; vr=r; va=a; vb=b; vc=c; vd=d;
  if (plein > 0.5) { vp = vec2((i<<1)&2, i&2); vq = vp*2.0-1.0; }
  else { vec2 k = vec2((i==1||i==2||i==4)?1.0:-1.0,(i==2||i==4||i==5)?1.0:-1.0), l = k*r.zw; float co=cos(a.x), si=sin(a.x); vp=(r.xy+vec2(l.x*co-l.y*si,l.x*si+l.y*co))/u[0].xy; vq=k; }
  gl_Position = vec4(vp.x*2.0-1.0, (vp.y*2.0-1.0)*retourne, 0.0, 1.0); }`;
    const sh = (t, s) => { const o = g.createShader(t); g.shaderSource(o, s); g.compileShader(o); if (!g.getShaderParameter(o, g.COMPILE_STATUS)) console.log(g.getShaderInfoLog(o)); return o; };
    const T = [], P = []; g.pixelStorei(g.UNPACK_ALIGNMENT, 1); const buf = g.createBuffer();
    for (const q of l) {
      if (q.q == 'tex') { const t = g.createTexture(); g.bindTexture(g.TEXTURE_2D, t); const i = q.f ? oct(f[q.f]) : null;
        if (q.r8) g.texImage2D(g.TEXTURE_2D, 0, g.R8, q.l, q.h, 0, g.RED, g.UNSIGNED_BYTE, i); else g.texImage2D(g.TEXTURE_2D, 0, g.RGBA8, q.l, q.h, 0, g.RGBA, g.UNSIGNED_BYTE, i);
        g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MAG_FILTER, g.LINEAR); if (i && !q.r8) g.generateMipmap(g.TEXTURE_2D); g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, i && !q.r8 ? g.LINEAR_MIPMAP_LINEAR : g.LINEAR); T[q.t] = { t, l: q.l, h: q.h, r8: q.r8, repete: q.repete }; }
      if (q.q == 'ecrit') { g.bindTexture(g.TEXTURE_2D, T[q.t].t); g.texSubImage2D(g.TEXTURE_2D, 0, q.x, q.y, q.l, q.h, T[q.t].r8 ? g.RED : g.RGBA, g.UNSIGNED_BYTE, oct(f[q.f])); }
      if (q.q == 'prog') { const o = g.createProgram(); g.attachShader(o, sh(g.VERTEX_SHADER, V)); g.attachShader(o, sh(g.FRAGMENT_SHADER, E + f[q.f] + '\nin vec2 vp, vq; flat in vec4 vr, va, vb, vc, vd; out vec4 o; void main() { o = peint(vp,vq,vr,va,vb,vc,vd); }')); g.linkProgram(o); if (!g.getProgramParameter(o, g.LINK_STATUS)) console.log(g.getProgramInfoLog(o)); P.push(o); }
      if (q.q == 'dessine') {
        const o = P[q.p], k = q.cible < 0 ? null : T[q.cible], w = n => g.getUniformLocation(o, n); g.useProgram(o);
        if (k) { k.fb = k.fb || g.createFramebuffer(); g.bindFramebuffer(g.FRAMEBUFFER, k.fb); g.framebufferTexture2D(g.FRAMEBUFFER, g.COLOR_ATTACHMENT0, g.TEXTURE_2D, k.t, 0); g.viewport(0, 0, k.l, k.h); } else { g.bindFramebuffer(g.FRAMEBUFFER, null); g.viewport(0, 0, fin.l, fin.h); }
        q.t.forEach((t, i) => { g.activeTexture(g.TEXTURE0 + i); g.bindTexture(g.TEXTURE_2D, T[t].t); for (const x of [g.TEXTURE_WRAP_S, g.TEXTURE_WRAP_T]) g.texParameteri(g.TEXTURE_2D, x, i == 2 ? g.REPEAT : g.CLAMP_TO_EDGE); g.uniform1i(w('t' + i), i); });
        g.uniform4fv(w('u'), q.u); g.uniform1f(w('plein'), q.formes ? 0 : 1); g.uniform1f(w('retourne'), k ? 1 : -1);
        if (q.peint) { g.enable(g.BLEND); g.blendFunc(g.ONE, g.ONE_MINUS_SRC_ALPHA); } else g.disable(g.BLEND);
        g.bindBuffer(g.ARRAY_BUFFER, buf); g.bufferData(g.ARRAY_BUFFER, new Float32Array(q.formes || 20), g.DYNAMIC_DRAW);
        for (let i = 0; i < 5; i++) { g.enableVertexAttribArray(i); g.vertexAttribPointer(i, 4, g.FLOAT, false, 80, i * 16); g.vertexAttribDivisor(i, 1); }
        if (q.formes) g.drawArraysInstanced(g.TRIANGLES, 0, 6, q.formes.length / 20); else g.drawArraysInstanced(g.TRIANGLES, 0, 3, 1);
        const e = g.getError(); if (e) console.log('erreur', e);
      }
    }
    return c.toDataURL('image/png');
  }, [l, f]);
  fs.writeFileSync(sortie, Buffer.from(url.split(',')[1], 'base64')); await b.close();
})();
