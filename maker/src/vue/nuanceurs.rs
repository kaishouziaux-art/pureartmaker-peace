//! Les nuanceurs, écrits une fois pour Direct3D et Metal. Images : 0 l'étang déjà peint, 1 les lettres, 2 le bruit, 3 le reflet des arbres.
//! u[0] : largeur, hauteur, temps, proportions. u[1] : où commence la rive, volume, goutte. u[8] à u[19] : les ronds dans l'eau. u[24] à u[31] : les nénuphars.

/// L'étang vu d'en haut : le fond, la lumière qui danse, le reflet des arbres, la rive.
pub const EAU: &str = r#"
/* la pente de l'eau : un souffle de vent, et les ronds */
vec2 pente(vec2 x) {
    float t = u[0].z;
    vec2 n = (tex2(x * 0.55 + vec2(t * 0.011, t * 0.007), 0.0).rg - v2(0.5)) * 0.9 + (tex2(x * 1.35 + vec2(-t * 0.013, t * 0.017), 0.0).gb - v2(0.5)) * 0.45;
    for (int i = 8; i < 20; i++) {
        vec4 o = u[i];
        if (o.w > 0.001) {
            vec2 d = x - vec2(o.x * u[0].w, o.y);
            float l = length(d) + 0.0001, f = l - o.z * 0.20;
            n += d / l * sin(f * 95.0) * exp(-f * f * 900.0) * o.w * exp(-o.z * 1.15) * 2.4;
        }
    }
    return n;
}
vec3 peint_fond(vec2 x) {
    float a = tex2(x * 0.9, 0.0).r, b = tex2(x * 2.7, 0.0).g, c = tex2(x * 8.0, 0.0).b;
    vec3 f = mix(vec3(0.16, 0.19, 0.10), vec3(0.34, 0.31, 0.19), a * 0.6 + b * 0.4);
    return f * (0.55 + 0.6 * b + 0.35 * c);
}
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    float t = u[0].z, rive = u[1].x;
    vec2 x = vec2(p.x * u[0].w, p.y);
    vec2 n = pente(x);
    /* la profondeur : tout pres de la rive, on voit le fond */
    float bord = rive + (tex2(vec2(x.x * 0.35, 0.3), 0.0).r - 0.5) * 0.05 + 0.004 * sin(t * 0.7 + x.x * 3.0);
    float loin = bord - p.y;
    float prof = 1.0 - exp(-max(loin, 0.0) * 4.2);
    vec2 y = x + n * 0.030;
    vec3 fond = peint_fond(y);
    /* la lumiere qui danse au fond */
    float k1 = tex2(y * 0.95 + vec2(t * 0.018, -t * 0.012), 0.0).r, k2 = tex2(y * 1.10 + vec2(-t * 0.016, t * 0.014) + v2(0.37), 0.0).g;
    float k = 1.0 - abs(k1 - k2) * 5.5;
    fond += vec3(0.50, 0.52, 0.30) * pow(max(k, 0.0), 4.0) * (0.55 - 0.42 * prof);
    vec3 creux = mix(vec3(0.030, 0.105, 0.085), vec3(0.008, 0.045, 0.045), smoothstep(0.1, 1.0, prof));
    vec3 eau = mix(fond * vec3(0.72, 0.95, 0.78), creux, 0.25 + 0.70 * prof);
    /* l'ombre des feuilles, posee plus bas dans l'eau */
    for (int i = 24; i < 32; i++) { vec4 f = u[i]; if (f.z > 0.0) { float l = length(x + n * 0.02 - vec2(f.x * u[0].w, f.y) - vec2(0.018, 0.030)); eau *= 1.0 - 0.62 * (1.0 - smoothstep(f.z * 0.80, f.z * 1.28, l)); } }
    /* le reflet : des arbres et du ciel, brises par les ronds */
    vec3 ciel = tex3(vec2(p.x, 0.96 - p.y * 0.95) + n * vec2(0.055, 0.085), 0.8).rgb;
    ciel = ciel * ciel;
    float cl = lum(ciel);
    eau += ciel * vec3(0.80, 0.92, 0.80) * (0.20 + 0.80 * prof) * (0.55 + 0.45 * smoothstep(0.1, 0.5, cl));
    /* le soleil sur les cretes */
    float s = max(dot(normalize(vec3(n.x * 1.6, n.y * 1.6, 1.0)), normalize(vec3(-0.30, -0.42, 1.0))), 0.0);
    eau += vec3(1.0, 0.95, 0.70) * (pow(s, 260.0) * 0.50 + pow(s, 30.0) * 0.045) * (0.4 + 0.6 * prof);
    eau += vec3(0.10, 0.16, 0.08) * u[1].y * (0.3 + max(n.x + n.y, 0.0) * 1.5);
    /* la rive : du sable mouille, puis sec */
    float g1 = tex2(x * 3.1, 0.0).r, g2 = tex2(x * 11.0, 0.0).g, g3 = tex2(x * 31.0, 0.0).b, sec = smoothstep(0.0, 0.10, -loin);
    vec3 sable = mix(vec3(0.17, 0.145, 0.095), vec3(0.37, 0.325, 0.235), sec * 0.75 + g1 * 0.25) * (0.58 + 0.34 * g1 + 0.30 * g2 + 0.28 * g3);
    sable *= 0.95 - 0.28 * smoothstep(0.08, 0.24, -loin);
    vec3 o = mix(eau, sable, smoothstep(-0.003, 0.003, -loin));
    o += vec3(0.55, 0.60, 0.50) * exp(-loin * loin * 90000.0) * (0.35 + 0.65 * g1);
    vec2 v = p - vec2(0.5, 0.46);
    o *= 1.0 - 0.75 * dot(v, v);
    return vec4(pow(max(o, v3(0.0)), v3(0.86)) + v3((hasard(p * u[0].xy) - 0.5) / 200.0), 1.0);
}
"#;

/// Tout ce qui est posé dessus. a.y dit quoi.
pub const INTERFACE: &str = r#"
float boite(vec2 x, vec2 h, float r) { vec2 e = abs(x) - h + v2(r); return length(max(e, v2(0.0))) + min(max(e.x, e.y), 0.0) - r; }
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    float g = a.y;
    vec2 x = q * r.zw;
    if (g < 0.5) { float l = tex1(mix(c.xy, c.zw, q * 0.5 + v2(0.5)), 0.0).r; return vec4(b.rgb, 1.0) * l * b.a; }
    if (g < 1.5) {                /* rectangle arrondi : c = rayon, bord, flou */
        float e = boite(x, r.zw - v2(c.z + 1.0), c.x);
        float f = 1.0 - smoothstep(-0.6 - c.z, 0.6 + c.z, e);
        if (c.y > 0.0) f *= smoothstep(-c.y - 0.6, -c.y + 0.6, e);
        return vec4(b.rgb, 1.0) * f * b.a;
    }
    if (g < 2.5) {                /* nenuphar : c = part dans le son, survol, choisi, graine. d = frappe */
        float R = r.z / 1.30, l = length(x) / R, an = arctan(x.y, x.x);
        float ond = tex2(vec2(an * 0.16 + c.w, c.w * 1.7), 0.0).r - 0.5;
        float ray = 1.0 + 0.055 * ond + 0.012 * sin(an * 7.0 + c.w * 20.0);
        float px = 1.5 / R;
        /* la fente, qui va presque au coeur */
        float fe = abs(an) - 0.03 - 0.17 * smoothstep(0.1, 1.0, l);
        float f = (1.0 - smoothstep(ray - px, ray + px, l)) * smoothstep(-px, px, max(fe * l, 0.06 - l));
        float dans = l / ray;
        /* les nervures partent du coeur et se divisent */
        float n1 = abs(sin(an * 6.5 + c.w * 6.0 + ond)), n2 = abs(sin(an * 13.0 + c.w * 12.0 + ond * 2.0));
        float nerv = (1.0 - smoothstep(0.0, 0.10 / (0.25 + dans), n1)) * 0.9 + (1.0 - smoothstep(0.0, 0.16 / (0.3 + dans), n2)) * 0.45 * smoothstep(0.35, 0.8, dans);
        float mot = tex2(x / R * 0.33 + v2(c.w * 3.1), 0.0).g, fin = tex2(x / R * 1.9 + v2(c.w), 0.0).b;
        vec3 v = mix(vec3(0.075, 0.215, 0.060), vec3(0.235, 0.420, 0.105), 0.25 + 0.75 * mot);
        v = mix(v, vec3(0.42, 0.52, 0.17), (1.0 - smoothstep(0.0, 0.5, dans)) * 0.35);
        v *= 0.80 + 0.35 * fin;
        v = mix(v, vec3(0.50, 0.62, 0.26), min(nerv, 1.0) * 0.36 * (1.0 - 0.5 * dans));
        /* le bord se releve : rouge dessous, clair dessus */
        v = mix(v, vec3(0.30, 0.13, 0.07), smoothstep(0.93, 1.0, dans) * 0.75);
        float lum2 = dot(x / R, vec2(-0.55, -0.75));
        v *= 0.86 + 0.26 * lum2;
        v += vec3(0.75, 0.85, 0.60) * smoothstep(0.90, 0.955, dans) * (1.0 - smoothstep(0.955, 0.985, dans)) * (0.15 + 0.45 * max(lum2, 0.0));
        /* la cire renvoie le ciel */
        vec3 ci = tex3(p * vec2(0.6, -0.6) + x / R * 0.06 + v2(0.9), 3.0).rgb;
        v += ci * ci * 0.16 * (0.5 + mot);
        v += vec3(0.16, 0.19, 0.06) * c.y + vec3(0.42, 0.46, 0.14) * c.x * (0.30 + 0.70 * (1.0 - dans) + d.x * 0.5) * 0.62;
        /* son halo sous l'eau : plus on l'entend, plus il brille */
        float h = exp(-max(l - 1.0, 0.0) * 13.0) * (1.0 - smoothstep(1.16, 1.30, l)) * (c.x * (0.34 + 0.5 * d.x) + 0.30 * c.z);
        vec3 hc = vec3(0.86, 0.95, 0.46);
        f *= b.a;
        return vec4(pow(max(v, v3(0.0)), v3(0.86)) * f + hc * h * (1.0 - f) * b.a, f);
    }
    if (g < 3.5) {                /* la goutte : tout l'etang dedans. c = survol, volume */
        float R = r.z / 1.5, l = length(x) / R;
        float f = 1.0 - smoothstep(1.0 - 1.5 / R, 1.0 + 0.5 / R, l);
        vec2 y = x / R;
        float z = sqrt(max(1.0 - l * l, 0.0));
        vec2 ctr = r.xy / u[0].xy;
        vec3 t = tex0(ctr - y * (0.9 + 1.2 * l * l) * R / u[0].xy * 1.7, 0.0).rgb * 1.28 + v3(0.05);
        t *= 1.0 - 0.52 * smoothstep(0.62, 1.0, l) * (0.55 - 0.45 * y.y);
        t += vec3(0.95, 1.0, 0.85) * (1.0 - smoothstep(0.09, 0.22, length((y - vec2(-0.36, -0.44)) * vec2(1.0, 1.35))));
        t += v3(0.4) * (1.0 - smoothstep(0.03, 0.08, length(y - vec2(-0.08, -0.66))));
        t += vec3(0.70, 0.80, 0.55) * smoothstep(0.55, 0.92, l) * smoothstep(0.2, 0.95, y.y) * 0.55;
        t += vec3(0.20, 0.22, 0.10) * (c.x * 0.6 + c.y * 1.4) * z;
        float om = (1.0 - smoothstep(0.55, 1.45, length(y - vec2(0.16, 0.26)))) * 0.50;
        float ha = exp(-max(l - 1.0, 0.0) * 7.0) * (1.0 - smoothstep(1.2, 1.5, l)) * (0.25 * c.x + 1.2 * c.y);
        return vec4(t * f + vec3(0.85, 0.95, 0.60) * ha * (1.0 - f), max(f, om * (1.0 - f))) * b.a;
    }
    if (g < 4.5) {                /* perle du chemin */
        float l = length(q);
        float f = (1.0 - smoothstep(0.42, 0.62, l)), h = exp(-l * l * 5.0) * (1.0 - smoothstep(0.7, 1.0, l)) * 0.5;
        float s = 1.0 - smoothstep(0.0, 0.3, length(q - vec2(-0.14, -0.18)));
        return vec4(b.rgb * (f * (0.55 + 0.45 * q.y) + h) + v3(s * 0.8 * f), f * 0.75) * b.a;
    }
    if (g < 5.5) {                /* galet : c = valeur, survol, graine, rayon. d.x : cran allume */
        float R = c.w, an = arctan(x.y, x.x), l = length(x) / R;
        float fo = tex2(vec2(an * 0.159 + 0.5, c.z), 0.0).r - 0.5;
        vec2 y = x / R * vec2(1.0, 1.10);
        float s = length(y) * (1.0 - 0.10 * fo);
        float f = 1.0 - smoothstep(1.0 - 1.5 / R, 1.0 + 0.5 / R, s);
        float z = sqrt(max(1.0 - s * s, 0.0)), gr = tex2(y * 0.21 + v2(c.z * 5.0), 0.0).g, gf = tex2(y * 1.3 + v2(c.z), 0.0).b;
        vec3 v = mix(vec3(0.20, 0.225, 0.205), vec3(0.42, 0.43, 0.375), gr) * (0.78 + 0.40 * gf);
        v *= 0.42 + 0.75 * z + 0.28 * dot(y, vec2(-0.5, -0.8));
        v += v3(0.28) * (1.0 - smoothstep(0.0, 0.42, length((y - vec2(-0.30, -0.42)) * vec2(0.8, 1.3))));
        v += vec3(0.10, 0.11, 0.06) * c.y;
        /* le trait clair du galet dit ou il en est */
        float ang = (c.x - 0.5) * 4.9;
        vec2 dir = vec2(sin(ang), -cos(ang));
        float lo = dot(y, dir), la = abs(dot(y, vec2(dir.y, -dir.x)));
        float tr = (1.0 - smoothstep(0.045, 0.085, la)) * smoothstep(0.28, 0.36, lo) * (1.0 - smoothstep(0.74, 0.82, lo));
        v = mix(v, vec3(0.97, 0.98, 0.86), tr * 0.95);
        /* l'anneau de mousse autour */
        float an2 = arctan(x.x, -x.y);
        float an0 = (an2 + 2.45) / 4.9;
        float anneau = (1.0 - smoothstep(0.035, 0.060, abs(l - 1.26))) * step(0.0, an0) * step(an0, 1.0);
        float plein = 1.0 - smoothstep(c.x - 0.004, c.x + 0.004, an0);
        vec3 mousse = vec3(0.72, 0.90, 0.30);
        float om = (1.0 - smoothstep(0.7, 1.35, length(x / R - vec2(0.10, 0.20)))) * 0.55;
        float al = max(f, max(om * (1.0 - f), anneau * (0.35 + 0.65 * plein)));
        vec3 o = pow(max(v, v3(0.0)), v3(0.86)) * f + mousse * anneau * plein * (1.0 - f);
        return vec4(o, al) * b.a;
    }
    if (g < 6.5) {                /* un trait de la forme du son : c = demi-largeur */
        float e = boite(x, r.zw - v2(1.0), r.z - 1.0);
        return vec4(b.rgb, 1.0) * (1.0 - smoothstep(-0.7, 0.7, e)) * b.a;
    }
    if (g < 7.5) {                /* voile sombre, plus dense a gauche ou en bas : c.x = sens */
        return vec4(0.01, 0.03, 0.02, 1.0) * b.a * smoothstep(0.0, 1.0, c.x > 0.5 ? p.y : 1.0 - p.y * 7.0);
    }
    return vec4(tex0(p, 0.0).rgb, 1.0);
}
"#;
