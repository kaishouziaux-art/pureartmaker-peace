//! Les nuanceurs, écrits une fois pour Direct3D et Metal. Images : 0 le décor déjà peint, 1 les lettres, 2 le bruit, 3 la photo de la forêt.
//! u[0] : largeur, hauteur, temps, proportions. u[1] : flou du décor de 0 à 1, volume, curseur entre A et B.

/// La forêt de Peace Melody. Floue et sombre derrière les ondes, pour qu'on ne voie qu'elles ; la brume y passe, le son l'éclaire.
pub const DECOR: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    float t = u[0].z, flou = u[1].x;
    /* la photo remplit la fenetre, sans se deformer */
    float k = u[0].w / 1.7777778;
    vec2 y = (p - v2(0.5)) * (k > 1.0 ? vec2(1.0, 1.0 / k) : vec2(k, 1.0)) * 0.97 + v2(0.5);
    y += (tex2(p * 0.35 + vec2(t * 0.010, t * 0.006), 0.0).rg - v2(0.5)) * 0.010;
    vec3 o = tex3(y, 0.0).rgb;
    if (flou > 0.0) {
        vec2 e = vec2(0.0040, 0.0071);
        vec3 f = (tex3(y + e * vec2(1.0, 0.4), 3.0).rgb + tex3(y + e * vec2(-0.4, 1.0), 3.0).rgb + tex3(y + e * vec2(-1.0, -0.4), 3.0).rgb + tex3(y + e * vec2(0.4, -1.0), 3.0).rgb) * 0.25;
        o = mix(o, f * 0.58, flou);
    }
    /* la brume */
    vec2 m = vec2(p.x * u[0].w, p.y);
    float br = tex2(m * 0.30 + vec2(t * 0.012, 0.0), 0.0).r * tex2(m * 0.55 + vec2(-t * 0.009, t * 0.004), 0.0).g;
    o += vec3(0.30, 0.42, 0.34) * br * 0.22;
    /* le son eclaire la clairiere, de sa couleur */
    vec2 v = (p - vec2(0.60, 0.48)) * vec2(1.0, 1.25);
    o += mix(vec3(0.50, 0.66, 0.16), vec3(0.22, 0.50, 0.66), u[1].z) * exp(-dot(v, v) * 7.0) * u[1].y * 0.42;
    vec2 w = p - vec2(0.5, 0.48);
    o *= 1.0 - 0.80 * dot(w, w);
    return vec4(max(o, v3(0.0)) + v3((hasard(p * u[0].xy) - 0.5) / 180.0), 1.0);
}
"#;

/// Tout ce qui est posé dessus. a.y dit quoi. Les brins, la rosée et les touches viennent de Peace Melody.
pub const INTERFACE: &str = r#"
vec3 ambiance(vec2 p) { vec3 c = tex3(p, 4.0).rgb; return c * c * 1.5; }
float boite(vec2 x, vec2 h, float r) { vec2 e = abs(x) - h + v2(r); return length(max(e, v2(0.0))) + min(max(e.x, e.y), 0.0) - r; }
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    float g = a.y, asp = u[0].w;
    vec2 x = q * r.zw;
    if (g < 0.5) { float l = tex1(mix(c.xy, c.zw, q * 0.5 + v2(0.5)), 0.0).r; return vec4(b.rgb, 1.0) * l * b.a; }
    if (g < 1.5) {                /* rectangle arrondi : c = rayon, bord, flou */
        float e = boite(x, r.zw - v2(c.z + 1.0), c.x);
        float f = 1.0 - smoothstep(-0.6 - c.z, 0.6 + c.z, e);
        if (c.y > 0.0) f *= smoothstep(-c.y - 0.6, -c.y + 0.6, e);
        return vec4(b.rgb, 1.0) * f * b.a;
    }
    if (g < 2.5) {                /* brin d'herbe : c = courbure, largeur, valeur, survol. d.y : fondu de la lumiere. b : sa couleur */
        float h = (1.0 - q.y) * 0.5, H = r.w * 2.0;
        float cx = c.x * h * h + sin(h * 5.0 + d.x) * c.y * 0.25;
        float pente = (2.0 * c.x * h + 5.0 * cos(h * 5.0 + d.x) * c.y * 0.25) / H;
        float larg = c.y * (1.0 - pow(h, 2.4)) * (0.50 + 0.50 * smoothstep(0.0, 0.30, h)) + 0.4;
        float e = (x.x - cx) / sqrt(1.0 + pente * pente);
        float f = 1.0 - smoothstep(-0.8, 0.8, abs(e) - larg);
        float cote = e / larg;
        float plein = 1.0 - smoothstep(c.z - 0.012 - d.y, c.z + 0.012 + d.y, h);
        vec3 t = mix(vec3(0.085, 0.150, 0.075), b.rgb * b.rgb, plein * (0.80 + 0.20 * h) + 0.08 * c.w);
        t *= 0.86 + 0.26 * cote * (cote > 0.0 ? 1.0 : 0.35) + 0.05 * sin(cote * 19.0);
        t *= 1.0 - 0.30 * exp(-cote * cote * 60.0) + 0.25 * exp(-(cote - 0.16) * (cote - 0.16) * 90.0) * plein;
        t += vec3(0.04, 0.06, 0.02) * c.w;
        f *= smoothstep(0.0, 0.04, h) * b.a;
        return vec4(sqrt(max(t, v3(0.0))) * f, f);
    }
    if (g < 3.5) {                /* goutte de rosee : la foret a l'envers dedans. c = rayon, survol, tremblement. b.rgb : la lueur */
        vec2 y = x / c.x;
        y.y *= 1.0 + 0.10 * y.y;
        y *= 1.0 + 0.05 * c.z * sin(3.0 * arctan(y.y, y.x) + u[0].z * 24.0);
        float l = length(y);
        float f = 1.0 - smoothstep(1.0 - 1.6 / c.x, 1.0, l);
        vec2 ctr = r.xy / u[0].xy;
        vec2 z = ctr * 0.3 + vec2(0.42, 0.34) - y * (0.55 + 0.50 * l * l) * vec2(0.52 / asp, 0.42);
        vec3 t = tex3(v2(1.0) - abs(v2(1.0) - abs(z)), 1.5).rgb * 1.12 + v3(0.05);
        t *= 1.10 - 0.70 * smoothstep(0.55, 1.0, l) * (0.60 - 0.40 * y.y);
        t += v3(0.85) * (1.0 - smoothstep(0.10, 0.20, length((y - vec2(-0.36, -0.44)) * vec2(1.0, 1.35))));
        t += v3(0.25) * (1.0 - smoothstep(0.03, 0.07, length(y - vec2(-0.10, -0.62))));
        t += (b.rgb * 0.55 + v3(0.12)) * smoothstep(0.10, 0.0, abs(l - 0.82)) * smoothstep(0.25, 0.9, y.y);
        t += v3(0.10) * c.y;
        float ha = (0.16 + 0.34 * c.y) * exp(-max(l - 1.0, 0.0) * 4.0) * (1.0 - f) * smoothstep(1.58, 1.15, l);
        return vec4(t * f + b.rgb * ha, f) * b.a;
    }
    if (g < 5.5) {                /* touches : c = enfoncee, energie, frottement. d = lumiere de la note */
        bool noire = g > 4.5;
        vec2 s = q * 0.5 + v2(0.5);
        float e = boite(x + vec2(0.0, 6.0), r.zw + vec2(-0.9, 6.0), noire ? 3.0 : 5.0);
        float f = 1.0 - smoothstep(-0.7, 0.7, e);
        vec2 m = vec2(p.x * asp, p.y);
        float tache = smoothstep(0.34, 0.66, tex2(m * 0.62 + vec2(-u[0].z * 0.010, u[0].z * 0.007), 0.0).r * 0.60 + tex2(m * 2.1 + vec2(-u[0].z * 0.022, u[0].z * 0.010), 0.0).g * 0.40);
        vec3 sol = vec3(0.90, 1.0, 0.86);
        vec3 t;
        if (noire) {
            float dos = smoothstep(0.90 + 0.05 * c.x, 0.86 + 0.05 * c.x, s.y);
            float bord = smoothstep(0.0, 0.16, s.x) * smoothstep(1.0, 0.84, s.x);
            t = mix(vec3(0.030, 0.034, 0.028), vec3(0.060, 0.066, 0.056), dos * bord) + sol * dos * bord * tache * 0.045;
            t += v3(0.10) * smoothstep(0.018, 0.0, abs(s.y - 0.875 - 0.05 * c.x)) * bord;
        } else {
            float lev = smoothstep(0.955, 0.94, s.y + 0.02 * c.x);
            t = vec3(0.96, 0.945, 0.885) * (0.74 + 0.26 * smoothstep(0.0, 0.55, s.y)) * mix(0.72, 1.0, lev);
            t *= mix(v3(0.76), sol, tache * (0.45 + 0.55 * s.y)) * 0.86;
            t *= 1.0 - 0.30 * smoothstep(3.0, 0.0, r.z - abs(x.x)) - 0.22 * c.x * (1.0 - s.y);
            t *= 1.0 - 0.45 * (1.0 - smoothstep(0.0, 0.16, s.y));
        }
        /* la note allume la touche par en dessous */
        float eg = c.y * 0.95;
        vec3 vive = max(mix(v3(lum(d.rgb)), d.rgb, 1.3), v3(0.0));
        t = mix(t, t * vive * 0.45 + vive * eg * (0.42 + 0.80 * exp(-s.y * 2.0)), min(eg * 1.5, 1.0)) + d.rgb * eg * eg * exp(-s.y * 6.0) * 0.5;
        t *= 1.0 - 0.40 * c.x * smoothstep(7.0, 0.0, r.z - abs(x.x));
        return vec4(pow(min(max(t, v3(0.0)), v3(1.0)), v3(0.72)) * f, f) * b.a;
    }
    if (g < 6.5) {                /* un trait d'onde, aux bouts ronds */
        float e = boite(x, r.zw - v2(1.0), r.z - 1.0);
        return vec4(b.rgb, 1.0) * (1.0 - smoothstep(-0.7, 0.7, e)) * b.a;
    }
    if (g < 7.5) {                /* triangle Lecture */
        float e = max((q.x - 0.85) * 0.5145 + abs(q.y) * 0.8575, -0.62 - q.x) * min(r.z, r.w);
        return vec4(b.rgb, 1.0) * (1.0 - smoothstep(-0.8, 0.8, e)) * b.a;
    }
    if (g < 8.5) {                /* halo doux : c.x = 1, de l'ombre ; 0, de la lumiere */
        float f = max(1.0 - length(q), 0.0);
        f = f * f * (3.0 - 2.0 * f) * b.a;
        return vec4(b.rgb * f, f * c.x);
    }
    return vec4(tex0(p, 0.0).rgb, 1.0);
}
"#;
