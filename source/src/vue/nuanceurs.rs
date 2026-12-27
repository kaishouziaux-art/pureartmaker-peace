//! Les nuanceurs, écrits une fois pour Direct3D et Metal (voir gpu.rs).
//!
//! u[0]  largeur, hauteur, temps, proportions        u[1]  lieu, ouverture, éveil, finesse de la photo
//! u[2]  Light, Bloom, Drift, Distance               u[3]  Memory, Wind, Water, Birds
//! u[4]  Night, rafale, graves, niveau               u[5]  caméra x y, phase du vent, battement
//! u[6]  cadrage : échelle xy, origine xy            u[7]  soleil dans la photo xy, force, soleil à l'écran x
//! u[8]  couleur du soleil, soleil à l'écran y       u[9]  brume rgb, densité
//! u[10] courant xy, vitesse, reflets                u[11] couleur des notes rgb, rayons des notes
//! u[12] lueurs : étroitesse, rayon, halo, surface   u[13] ombre sous les textes : gauche, droite, bas, force
//! u[14] etalonnage : rouge, vert, bleu, saturation
//! u[15] horizon de l'eau, début des boutons du haut, agrandissement de la photo, bas du bloc de droite
//! u[16..24] ronds dans l'eau : xy photo, âge, force
//! u[24..40] lueurs : xy écran, profondeur, force
//! u[40..56] faisceaux : x écran, énergie, largeur, teinte

/// La photo, vivante : vent, eau, brume, nuit, lueurs. Alpha : ce qui fait des rayons.
pub const SCENE: &str = r#"
vec4 peint(vec2 p, vec2 q0, vec4 r0, vec4 a0, vec4 b0, vec4 c0, vec4 d0) {
    float T = u[0].z, asp = u[0].w, lod = u[1].w;
    vec2 k = p - v2(0.5);
    vec2 q = (k * (0.955 - 0.012 * u[4].z) + v2(0.5)) * u[6].xy + u[6].zw;
    /* profondeur tres floue pour deplacer, nette pour eclairer : sinon l'image s'etire au bord des troncs */
    q += u[5].xy * ((tex1(q, 5.0).r + tex1(q, 6.0).r) * 0.5 - 0.35) * 0.024;
    vec4 m = tex1(q, 2.0);
    float large = tex1(q, 4.0).b;
    float coule = smoothstep(0.25, 0.47, large);

    /* vent : de grands souffles et de petits frissons, seulement sur ce qui plie */
    vec4 n1 = tex2(q * vec2(1.3, 1.1) + vec2(-u[5].z * 0.09, u[5].z * 0.012), 0.0);
    vec4 n2 = tex2(q * vec2(6.1, 4.7) + vec2(-u[5].z * 0.27, u[5].z * 0.06), 0.0);
    float raf = u[4].y * (0.3 + 1.4 * n1.r);
    vec2 w = (n1.gb - v2(0.5)) * 2.4 + (n2.rg - v2(0.5)) * 1.2;
    /* une feuille qui bouge ne doit pas arracher un bout du tronc devant elle */
    /* pres d'un tronc, le vent se calme peu a peu : une limite nette l'effilocherait */
    float souple = m.g * smoothstep(0.30, 0.90, tex1(q, 5.0).g);
    vec2 qv = q + w * souple * (0.10 + 0.90 * u[3].y) * (0.20 + raf) * 0.012;
    float arrache = smoothstep(0.03, 0.10, tex1(qv, 0.0).r - tex1(q, 1.0).r);
    q = mix(qv, q, arrache);
    m = tex1(q, 0.0);

    float eau = smoothstep(0.02, 0.12, m.b);
    float reflet = 0.0;
    vec3 x;
    if (eau > 0.01) {
        /* au bord d'une eau dormante, le masque passe par la valeur du courant : on regarde aussi un peu plus loin */
        float calme = smoothstep(0.60, 0.85, max(m.b, tex1(q + vec2(0.012, 0.022), 3.0).b));
        /* un vrai plan d'eau : les vagues se tassent vers l'horizon */
        float z0 = 1.0 / (max(q.y - u[15].x, 0.0) + 0.045);
        /* les vagues meurent sur la rive : sinon la roche ondulerait avec elles */
        float rive = smoothstep(0.52, 0.95, large / max(m.b, 0.05));
        vec2 s = vec2((q.x - 0.5) * z0 * 0.50, z0 * 0.36) - u[10].xy * T * 1.6;
        float ls = 2.0 * log2(z0) - 3.7;
        vec4 w1 = tex2(s + vec2(T * 0.011, T * 0.026), max(ls, 0.0));
        vec4 w2 = tex2(s * 2.3 + vec2(-T * 0.023, T * 0.041), max(ls + 1.2, 0.0));
        vec2 h = (w1.rg - v2(0.5)) * 1.3 + (w2.gb - v2(0.5)) * 0.8;
        vec2 dq = h * (0.0012 + 0.0100 * u[3].z * (0.5 + 0.5 * raf)) * (0.25 + 2.2 / (1.0 + z0 * 0.3)) * vec2(0.7, 1.5);
        for (int i = 0; i < 8; i++) {
            vec4 o = u[16 + i];
            if (o.w > 0.003) {
                vec2 e = (q - o.xy) * vec2(1.3333, 3.1);
                float L = length(e) + 0.0001;
                float zz = L - o.z * 0.17;
                float v = sin(zz * 130.0) * exp(-zz * zz * 700.0) * o.w * exp(-o.z * 0.75);
                dq += e / L * v * 0.010 / (1.0 + 3.0 * L);
                reflet += max(v, 0.0) * 1.1;
            }
        }
        dq *= rive;
        vec2 cr = u[10].xy * (1.0 - calme) * coule;
        float f1 = fract(T * u[10].z), f2 = fract(T * u[10].z + 0.5);
        vec3 e1 = tex0(q + dq - cr * (f1 - 0.5), lod).rgb, e2 = tex0(q + dq - cr * (f2 - 0.5), lod).rgb;
        x = mix(lineaire(e1), lineaire(e2), abs(f1 * 2.0 - 1.0));
        /* des eclats de soleil sur les vagues */
        float br = smoothstep(0.60, 0.86, w1.b * 0.45 + w2.r * 0.55 + (w2.a - 0.5) * 0.05);
        /* ils se rassemblent sous le soleil, comme sur un vrai lac */
        float sx = q.x - u[7].x;
        reflet += br * u[10].w * (0.3 + 0.7 * calme) * (0.4 + u[3].z) * smoothstep(2.6, 5.0, z0) * 1.7 * exp(-sx * sx * 26.0);
        reflet *= min(lum(x) * 1.2 + 0.05, 2.0);
    } else {
        x = lineaire(tex0(q, lod).rgb);
    }

    /* la foret endormie est un peu plus pale */
    float L0 = lum(x);
    float sat = u[14].w * (0.72 + 0.28 * u[1].z);
    x = max(mix(v3(L0), x, mix(sat, min(sat, 1.0), smoothstep(0.5, 1.8, L0))), v3(0.0)) * u[14].rgb;
    vec3 albedo = x / (0.30 + L0);
    float ciel = m.a * (1.0 - eau);

    /* soleil et brume : plus c'est loin, plus on s'y perd */
    vec2 ds = (q - u[7].xy) * vec2(1.3333, 1.0);
    float pres_soleil = exp(-dot(ds, ds) * 7.0);
    float loin = 1.0 - m.r;
    float nb = tex2(p * vec2(0.9, 1.7) + vec2(T * 0.007 + u[5].z * 0.006, -T * 0.002), 0.0).r;
    float dens = u[9].w + 1.9 * u[2].w * u[2].w;
    float br = (1.0 - exp(-dens * pow(loin, 3.4) * (0.55 + 0.95 * nb))) * 0.88;
    vec3 brume = u[9].rgb + u[8].rgb * pres_soleil * u[7].z * 0.7;
    /* sur un lac, la brume se pose aussi sur l'eau, et s'efface en venant vers nous */
    x = mix(x, brume, br * (1.0 - 0.35 * eau * smoothstep(0.0, 0.16, q.y - u[15].x)));
    x += u[8].rgb * reflet;

    /* nuit : on passe par un crepuscule rose, puis le bleu de la lune */
    float nuit = u[4].x;
    if (nuit > 0.002) {
        float L = lum(x);
        /* les feuilles brulees par le soleil redeviennent sombres : la lune n'eblouit pas */
        vec3 lune = mix(v3(L), x, 0.35) / (0.80 + 0.32 * L) * (1.0 - 0.55 * smoothstep(1.0, 5.0, L) * pres_soleil * (1.0 - eau) * (1.0 - br)) * vec3(0.020, 0.036, 0.070) + vec3(0.0012, 0.0022, 0.0055);
        vec3 cn = vec3(0.010, 0.019, 0.050) * (1.5 - p.y) + min(L, 6.0) * vec3(0.0030, 0.0050, 0.0105);
        cn += vec3(0.10, 0.15, 0.26) * pres_soleil * 0.55;
        lune = mix(lune, cn, max(ciel, br * 0.55));
        /* etoiles */
        vec2 g = p * vec2(asp, 1.0) * 74.0;
        vec2 gi = floor(g);
        float h = hasard(gi + v2(3.0));
        vec2 ge = g - gi - vec2(hasard(gi + v2(17.0)), hasard(gi + v2(41.0))) * 0.7 - v2(0.15);
        lune += vec3(0.75, 0.85, 1.0) * smoothstep(0.90, 1.0, h) * exp(-dot(ge, ge) * 190.0) * ciel * (0.55 + 0.45 * sin(T * (1.0 + 3.0 * h) + h * 60.0)) * 1.3;
        float t = smoothstep(0.0, 1.0, nuit);
        vec3 soir = v3(1.0) + vec3(0.55, -0.12, 0.10) * 4.0 * t * (1.0 - t) * (0.35 + 0.65 * br);
        x = exp2(mix(log2(x + v3(0.0004)), log2(lune + v3(0.0004)), t)) * soir;
        ciel *= 1.0 - 0.75 * t;
    }
    x *= exp2((u[2].x - 0.5) * 2.4 * (1.0 - 0.45 * nuit));
    x = mix(x, x * vec3(1.10, 1.0, 0.84), (u[2].x - 0.5) * 0.9);

    /* lueurs des notes : elles passent derriere les troncs et eclairent les feuilles */
    float halo = 0.0, surf = 0.0;
    for (int j = 0; j < 16; j++) {
        vec4 g = u[24 + j];
        if (g.w > 0.002) {
            vec2 e = (p - g.xy) * vec2(asp, 1.0);
            float d2 = dot(e, e);
            float devant = smoothstep(g.z - 0.03, g.z + 0.05, m.r);
            halo += g.w * exp(-sqrt(d2) * u[12].x) * (1.0 - devant);
            surf += g.w * u[12].y / (u[12].y + d2) * (1.0 - 0.6 * devant);
        }
    }
    x += u[11].rgb * (halo * u[12].z + surf * u[12].w * albedo * (1.0 - 0.9 * ciel));

    float source = ciel * min(lum(x), 5.0) * (0.12 + pres_soleil) + reflet * 0.0;
    return vec4(min(x, v3(40.0)), source);
}
"#;

/// Les petites choses qui volent. a.y : genre, a.z : profondeur, b : couleur et noirceur, c : réglages.
pub const ECLATS: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    float genre = a.y;
    float f = 0.0;
    float devant = smoothstep(a.z - 0.02, a.z + 0.05, tex1(((p - v2(0.5)) * 0.955 + v2(0.5)) * u[6].xy + u[6].zw, 0.0).r);
    if (genre < 0.5) {            /* poussiere, pollen, luciole : un point doux avec un coeur */
        float l = dot(q, q);
        f = max(exp(-l * 5.0) - 0.007, 0.0) * c.x + max(exp(-l * 60.0) - 0.007, 0.0) * c.y;
    } else if (genre < 1.5) {     /* trait de pluie */
        f = exp(-q.x * q.x * 6.0) * (1.0 - q.y * q.y) * (0.6 + 0.4 * q.y);
        devant *= 0.6;
    } else if (genre < 2.5) {     /* oiseau : deux ailes qui battent, un corps */
        float aile = c.x;
        float ax = abs(q.x);
        float y = q.y + aile * (ax * 1.1 - ax * ax * 0.35) - 0.05;
        float ep = 0.13 * (1.0 - ax) * (1.0 - 0.55 * ax) + 0.015;
        float corps = length(vec2(q.x * 5.5, (q.y - 0.02) * 3.4)) - 0.42;
        f = max(smoothstep(0.03, -0.03, abs(y) - ep) * step(ax, 0.97), smoothstep(0.10, -0.10, corps));
    } else if (genre < 3.5) {     /* feuille qui tombe */
        float x = q.x, y = q.y * c.x;
        float l = 0.62 * (1.0 - x * x) * (1.0 - 0.25 * x);
        f = smoothstep(0.08, -0.08, abs(q.y) - l * abs(c.x)) * (0.75 + 0.25 * step(abs(q.y), 0.05));
    } else if (genre < 4.5) {     /* eclat de soleil sur une vague */
        float x1 = q.x + 0.25 * q.y;
        f = exp(-x1 * x1 * 6.0 - q.y * q.y * 70.0) * (1.0 - smoothstep(0.6, 1.0, abs(q.x)));
    } else {                      /* colonne de lumiere brisee par les vagues */
        float y = q.y * 0.5 + 0.5;
        vec4 n = tex2(vec2(p.x * 2.2 + c.y, p.y * 21.0 / (0.35 + y) - u[0].z * 0.10), 0.0);
        float larg = (0.12 + 0.42 * y) * (0.5 + 1.1 * n.r);
        float bris = smoothstep(0.36, 0.62, n.g * 0.65 + n.b * 0.35 + 0.16 * (1.0 - y));
        f = exp(-q.x * q.x / (larg * larg)) * bris * smoothstep(0.0, 0.03, y) * (1.0 - smoothstep(0.35, 1.0, y));
        devant = 1.0 - smoothstep(0.55, 0.9, tex1(((p - v2(0.5)) * 0.955 + v2(0.5)) * u[6].xy + u[6].zw, 0.0).b);
    }
    f *= 1.0 - devant;
    return vec4(b.rgb * f, b.a * f);
}
"#;

/// Réduit de moitié en adoucissant.
pub const REDUIT: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    vec2 h = v2(1.0) / u[0].xy;
    vec4 s = tex0(p, 0.0) * 4.0 + tex0(p + h * vec2(-0.5, -0.5), 0.0) + tex0(p + h * vec2(0.5, -0.5), 0.0) + tex0(p + h * vec2(-0.5, 0.5), 0.0) + tex0(p + h * vec2(0.5, 0.5), 0.0);
    return min(s * 0.125, v4(9.0));
}
"#;

/// Remonte d'un étage : l'image floue du dessous, plus celle de cet étage.
pub const MONTE: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    vec2 h = v2(0.75) / u[0].xy;
    vec4 s = tex0(p + vec2(-h.x * 2.0, 0.0), 0.0) + tex0(p + vec2(h.x * 2.0, 0.0), 0.0) + tex0(p + vec2(0.0, -h.y * 2.0), 0.0) + tex0(p + vec2(0.0, h.y * 2.0), 0.0);
    s += (tex0(p + vec2(-h.x, -h.y), 0.0) + tex0(p + vec2(h.x, -h.y), 0.0) + tex0(p + vec2(-h.x, h.y), 0.0) + tex0(p + vec2(h.x, h.y), 0.0)) * 2.0;
    return mix(tex1(p, 0.0), s / 12.0, u[1].x);
}
"#;

/// Les rayons : on tire la lumière du ciel depuis le soleil.
pub const RAYONS: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    vec2 pas = (vec2(u[7].w, u[8].w) - p) * 0.92 / 30.0;
    vec2 x = p + pas * hasard(p * u[0].xy + v2(fract(u[0].z) * 61.0));
    float s = 0.0, f = 1.0;
    for (int i = 0; i < 30; i++) { s += tex0(x, 0.0).a * f; f *= 0.962; x += pas; }
    return v4(s / 18.0);
}
"#;

/// La coulure des vieux capteurs CCD : une source trop forte bave sur toute sa colonne.
pub const COULURE: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    vec3 s = v3(0.0);
    for (int i = 0; i < 40; i++) { vec3 x = tex0(vec2(p.x, (float(i) + 0.5) / 40.0), 0.0).rgb; s += x * smoothstep(5.0, 9.0, lum(x)); }
    return vec4(s / 40.0, 1.0);
}
"#;

/// L'image finale, telle qu'un vieil appareil photo numérique l'aurait prise.
pub const FINAL: &str = r#"
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c0, vec4 d) {
    float mem = u[3].x, asp = u[0].w, T = u[0].z;
    float basse = smoothstep(0.12, 1.0, mem);
    float lignes = u[0].y * pow(300.0 / max(u[0].y, 300.0), basse);
    vec2 px = vec2(1.0 / (lignes * asp), 1.0 / lignes);
    vec2 g = mix(p, (floor(p / px) + v2(0.5)) * px, smoothstep(0.55, 0.85, mem));

    /* accentuation trop forte et couleurs qui bavent */
    vec3 c = tex0(g, 0.0).rgb;
    /* en 4K la photo est agrandie : on accentue des details plus larges, et plus fort */
    vec2 pr = px * u[15].z;
    vec3 f = (tex0(g + vec2(pr.x, 0.0), 0.0).rgb + tex0(g - vec2(pr.x, 0.0), 0.0).rgb + tex0(g + vec2(0.0, pr.y), 0.0).rgb + tex0(g - vec2(0.0, pr.y), 0.0).rgb) * 0.25;
    /* contre un ciel tres clair, le bord d'une feuille fonce un peu, sans devenir noir */
    c += max((c - f) * (0.25 + 1.1 * basse + 0.9 * (u[15].z - 1.0)), c * (-0.18 - 0.50 * basse));
    vec3 flou = tex1(p, 0.0).rgb;
    c = mix(c, lum(c) * (f + v3(0.02)) / (lum(f) + 0.02), basse * 0.7);

    /* lumiere qui deborde, rayons, coulure */
    c = mix(c, flou, 0.05 + 0.20 * u[2].y + 0.05 * mem) + flou * 0.10 * max(u[2].y - 1.0, 0.0);
    float ra = tex3(p, 0.0).r;
    c += u[8].rgb * ra * (0.25 + ra) * u[7].z * (0.22 + 0.9 * u[11].w) * (1.0 - 0.75 * u[4].x);
    c += tex4(vec2(p.x, 0.5), 0.0).rgb * vec3(1.0, 0.40, 0.92) * mem * 0.10;
    /* le soleil trace une ligne nette, du haut en bas ; discrete meme quand il est tres fort */
    float es = abs(p.x - u[7].w) * asp;
    float fs = min(lum(tex1(vec2(u[7].w, u[8].w), 0.0).rgb), 5.0) * 0.2 * mem * min(u[7].z, 0.26) * (0.6 + 1.0 * u[4].w) * (1.0 - u[4].x);
    c = mix(c, c * vec3(1.0, 0.55, 0.95), min(fs * 1.4, 0.75) * exp(-es * 60.0));
    c += (v3(1.3 * exp(-es * es * 160000.0)) + vec3(1.0, 0.16, 0.80) * 0.95 * exp(-es * 55.0)) * fs * 1.6;

    /* faisceaux des notes : le meme defaut de capteur, mais c'est toi qui le joues */
    for (int i = 0; i < 16; i++) {
        vec4 o = u[40 + i];
        if (o.y > 0.002) {
            float e = abs(p.x - o.x) * asp;
            float coeur = exp(-e * e / (o.z * o.z));
            float voile = exp(-e / (o.z * 6.0));
            float haut = 0.42 + 0.58 * smoothstep(0.0, 0.85, p.y);
            float strie = 0.90 + 0.10 * sin(p.x * u[0].x * 1.05);
            vec3 bord = mix(vec3(1.0, 0.22, 0.86), vec3(0.62, 1.0, 0.36), o.w);
            c += (v3(coeur * 3.4) + bord * (voile * 0.50 + coeur * 0.9)) * o.y * haut * strie;
        }
    }

    c *= u[1].y;
    c = c * 0.70;
    c = (c * (2.51 * c + v3(0.03))) / (c * (2.43 * c + v3(0.59)) + v3(0.14));
    c = pow(min(max(c, v3(0.0)), v3(1.0)), v3(0.4545));

    /* teinte de vieux capteur : ombres vertes, blancs un peu roses */
    float l = lum(c);
    c += (vec3(-0.012, 0.016, 0.004) * (1.0 - l) + vec3(0.018, -0.010, 0.014) * l) * (0.4 + 1.6 * mem);
    c = mix(c, c * 0.94 + v3(0.025), mem);

    /* de l'ombre sous les textes, comme sous des branches */
    vec4 o = tex2(p * vec2(0.8, 0.6) + vec2(-u[5].z * 0.010, u[5].z * 0.003), 0.0);
    float om = max(1.0 - smoothstep(0.0, 1.0, p.x / max(u[13].x, 0.001) + (o.r - 0.5) * 0.25), 1.0 - smoothstep(0.0, 1.0, (1.0 - p.x) / max(u[13].y, 0.001) + (o.g - 0.5) * 0.25));
    om = max(om, 0.8 * (1.0 - smoothstep(0.0, 1.0, (1.0 - p.y) / max(u[13].z, 0.001))));
    /* un peu plus sous les boutons du haut, meme quand le ciel est blanc */
    float ht = (1.0 - smoothstep(0.02, 0.36, p.y + (o.r - 0.5) * 0.04)) * smoothstep(u[15].y - 0.30, u[15].y + 0.03, p.x + (o.g - 0.5) * 0.04);
    /* derriere les reglages de droite, l'ombre est pleine, puis elle fond doucement tout autour */
    vec2 bd = max(vec2(1.0 - p.x - u[13].y, p.y - u[15].w), v2(0.0)) * vec2(asp, 1.0) * (2.5 + 0.7 * (o.g - 0.5));
    om = max(om * u[13].w, (1.0 - (1.0 - exp(-dot(bd, bd) * 2.1)) * (1.0 - 0.88 * ht)) * min(u[13].w * 1.2, 1.0));
    /* elle retient surtout ce qui est clair, et prend la couleur de l'air du lieu */
    c = mix(c, c / (1.0 + 2.8 * lum(c)) * mix(v3(1.0), u[9].rgb / lum(u[9].rgb), 0.55), om);

    vec2 k = p - v2(0.5);
    c *= 1.0 - 0.55 * dot(k, k);
    vec4 gr = tex2(p * u[0].xy / 256.0 * min(1.0, lignes / u[0].y + 0.15) + vec2(hasard(vec2(T * 7.0, 1.0)), hasard(vec2(T * 5.0, 9.0))), 0.0);
    vec4 gc = tex2(p * u[0].xy / 610.0 + vec2(hasard(vec2(T * 3.0, 5.0)), hasard(vec2(T * 11.0, 2.0))), 0.0);
    c += (v3(gr.a - 0.5) * 0.7 + (vec3(gr.a, gc.a, 1.0 - gr.a) - v3(0.5)) * 0.8 * mem) * (0.018 + 0.085 * mem) * (1.0 - 0.55 * l);
    return vec4(c, 1.0);
}
"#;

/// La branche : son bois et ses feuilles. a.y : genre. t0 feuilles, t1 relief (pentes en rouge et vert, découpe en bleu), t2 écorce, t3 image floue.
pub const BRANCHE: &str = r#"
vec3 ambiance(vec2 p) { vec3 c = tex3(p, 0.0).rgb * u[1].y * 0.8; return c / (v3(1.0) + c); }
vec3 montre(vec3 t) { t = max(t, v3(0.0)); return pow(t * (v3(1.0) + t * 0.12) / (v3(1.0) + t * 0.62), v3(0.4545)); }
/* du repere de la forme a celui de l'ecran */
vec2 tourne(vec2 n, float an) { float co = cos(an), si = sin(an); return vec2(n.x * co - n.y * si, n.x * si + n.y * co); }
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    vec2 x = q * r.zw;
    float nuit = u[4].x;
    /* le jour vient du soleil de la photo, toujours un peu d'en haut et de devant */
    vec2 vers = (vec2(u[7].w, u[8].w) - p) * vec2(u[0].w, 1.0);
    vec3 L = normalize(vec3(vers.x * 0.8, min(vers.y, 0.0) * 0.5 - 0.60, 0.72));
    vec3 ciel = ambiance(vec2(p.x, p.y * 0.5)) * 1.15 + v3(0.05);
    vec3 soleil = u[8].rgb * (0.62 + 0.55 * u[7].z) * (1.0 - 0.82 * nuit) + vec3(0.12, 0.18, 0.26) * nuit;

    if (a.y < 11.5) {             /* un bout de bois : c = rayon, chemin parcouru, pixels par point, survol. b = lumiere des notes. d.x : pente du rayon */
        float R = c.x + x.x * d.x;
        float s = c.y + x.x / c.z, bord = x.y > 0.0 ? 1.0 : -1.0;
        /* le contour suit les bosses de l'ecorce, et la mousse y fait un duvet */
        float bosse = lum(tex2(vec2(s / 260.0, 0.25 + 0.2 * bord), 1.0).rgb);
        float duvet = tex2(vec2(s / 36.0, 0.61), 0.0).g;
        R *= 0.93 + 0.22 * bosse;
        if (bord < 0.0) R += c.z * 2.6 * duvet * smoothstep(3.0, 9.0, c.x / c.z);
        float v = clamp(x.y / R, -1.0, 1.0);
        float f = 1.0 - smoothstep(-1.0, 0.7, abs(x.y) - R);
        if (f < 0.004) return v4(0.0);
        float tour = arctan(v, sqrt(max(1.0 - v * v, 0.0)));
        vec2 t = vec2(s / 460.0, tour * c.x / c.z / 230.0 + 0.37);
        float lod = max(1.15 - log2(c.z), 0.0);
        vec3 e = tex2(t, lod).rgb;
        float l0 = lum(e), pas = 0.0022;
        float gx = lum(tex2(t + vec2(pas, 0.0), lod).rgb) - l0, gy = lum(tex2(t + vec2(0.0, pas * 2.0), lod).rgb) - l0;
        vec2 n = tourne(vec2(-gx * 3.4, v - gy * 3.4), a.x);
        vec3 N = normalize(vec3(n, sqrt(max(1.0 - v * v, 0.0)) + 0.10));
        vec3 alb = pow(e, v3(2.2)) * 1.55;
        /* la mousse pousse sur le dessus */
        float dessus = -N.y;
        float vert = smoothstep(0.05, 0.75, dessus + (tex2(t * 2.3 + v2(0.31), lod).g - 0.42) * 1.5);
        alb = mix(alb, vec3(0.150, 0.235, 0.030) * (0.35 + 2.1 * l0), vert * 0.80);
        float dif = max(dot(N, L), 0.0);
        vec3 o = alb * (ciel * (0.50 + 0.55 * dessus) * 1.25 + soleil * dif * 1.55 + v3(0.05));
        o += alb * soleil * pow(max(1.0 - N.z, 0.0), 2.5) * max(dessus, 0.0) * 2.4;
        o *= 0.55 + 0.45 * smoothstep(0.10, 0.34, l0);
        /* la lumiere des notes court sous l'ecorce et sort par les fentes */
        float fente = 1.0 - smoothstep(0.10, 0.42, l0);
        o += b.rgb * (alb * 3.6 + v3(0.03) + v3(0.95) * fente * fente) * (0.25 + 0.75 * N.z);
        o *= 1.0 + 0.45 * c.w;
        return vec4(montre(o) * f, f) * b.a;
    }

    /* une feuille : c = case de l'image, sens, pli, valeur. d = survol, sommeil, lumiere des notes, flou */
    float h = 0.5 - 0.5 * q.y;
    float X = q.x * 1.5 - c.z * h * h;
    float bord = 1.0 - smoothstep(0.90, 1.0, abs(X));
    if (bord < 0.004) return v4(0.0);
    float li = floor(c.x / 3.0), co = c.x - 3.0 * li;
    vec2 t = vec2((co + 0.5 + 0.5 * X * c.y) / 3.0, (li + 0.5 + 0.5 * q.y) * 0.5);
    float lod = max(log2(256.0 / r.w) - 0.4, 0.0) + d.w;
    vec4 re = tex1(t, lod);
    if (a.y > 12.5) return vec4(0.0, 0.012, 0.0, 1.0) * re.b * bord * b.a;      /* son ombre */
    float f = (d.w > 0.0 ? re.b : smoothstep(0.30, 0.70, re.b)) * bord;
    if (f < 0.004) return v4(0.0);
    vec3 alb = pow(tex0(t, lod).rgb, v3(2.2));
    /* une feuille n'est jamais plate : pliee sur sa nervure, la pointe qui retombe */
    vec2 n = (re.rg - v2(0.502)) * 2.2;
    n.x = n.x * c.y + 0.50 * tanh(X * 5.0) * smoothstep(0.05, 0.3, h);
    n.y += (h - 0.52) * 0.85;
    vec3 N = normalize(vec3(tourne(n, a.x), 1.0));
    float dif = max(dot(N, L), 0.0);
    vec3 derriere = ambiance(p);
    vec3 o = alb * (ciel * (0.62 - 0.40 * N.y) * 1.35 + soleil * dif * 1.75 + v3(0.05));
    /* le jour passe au travers */
    o += alb * vec3(1.25, 1.15, 0.35) * (derriere * 0.85 + soleil * 0.42 * (1.0 - dif));
    vec3 H = normalize(L + vec3(0.0, 0.0, 1.0));
    o += soleil * 0.16 * pow(max(dot(N, H), 0.0), 26.0);
    o *= (0.60 + 0.46 * c.w) * (0.55 + 0.45 * smoothstep(0.02, 0.30, h));
    o = mix(o, lum(o) * vec3(0.92, 0.80, 0.56) * 0.62, 0.80 * d.y);
    float lisere = 1.0 - smoothstep(0.45, 0.98, tex1(t, lod + 2.2).b);
    o += d.x * (o * 0.38 + vec3(0.42, 0.62, 0.16) * lisere);
    o += u[11].rgb * d.z * (alb * 3.2 + v3(0.05) + v3(0.35) * lisere);
    return vec4(montre(o) * f, f) * b.a;
}
"#;

/// L'interface : image, textes, herbe, gouttes, touches. a.y : genre. t0 image, t1 lettres, t2 bruit, t3 image floue, t4 image en petit.
pub const INTERFACE: &str = r#"
/* ce qu'on voit a travers une goutte : tout le paysage, tout petit, a l'envers */
vec3 loupe(vec2 p) {
    vec3 c = tex4(vec2(1.0, 1.0) - abs(vec2(1.0, 1.0) - abs(p)), 0.0).rgb * u[1].y * 0.62;
    c = (c * (2.51 * c + v3(0.03))) / (c * (2.43 * c + v3(0.59)) + v3(0.14));
    return pow(min(max(c, v3(0.0)), v3(1.0)), v3(0.4545));
}
vec3 ambiance(vec2 p) { vec3 c = tex3(p, 0.0).rgb * u[1].y * 0.8; return c / (v3(1.0) + c); }
float boite(vec2 x, vec2 h, float r) { vec2 e = abs(x) - h + v2(r); return length(max(e, v2(0.0))) + min(max(e.x, e.y), 0.0) - r; }
vec4 peint(vec2 p, vec2 q, vec4 r, vec4 a, vec4 b, vec4 c, vec4 d) {
    float g = a.y, asp = u[0].w;
    vec2 x = q * r.zw;
    if (g < 0.5) {                /* lettre */
        float l = tex1(mix(c.xy, c.zw, q * 0.5 + v2(0.5)), 0.0).r;
        return vec4(b.rgb, 1.0) * l * b.a;
    }
    if (g < 1.5) {                /* rectangle arrondi : c = rayon, bord, flou */
        float e = boite(x, r.zw - v2(c.z + 1.0), c.x);
        float f = 1.0 - smoothstep(-0.6 - c.z, 0.6 + c.z, e);
        if (c.y > 0.0) f *= smoothstep(-c.y - 0.6, -c.y + 0.6, e);
        return vec4(b.rgb, 1.0) * f * b.a;
    }
    if (g < 2.5) {                /* brin d'herbe : c = courbure, largeur, valeur, survol. d.y : fondu de la lumiere */
        float h = (1.0 - q.y) * 0.5, H = r.w * 2.0;
        float cx = c.x * h * h + sin(h * 5.0 + d.x) * c.y * 0.25;
        float pente = (2.0 * c.x * h + 5.0 * cos(h * 5.0 + d.x) * c.y * 0.25) / H;
        float larg = c.y * (1.0 - pow(h, 2.4)) * (0.50 + 0.50 * smoothstep(0.0, 0.30, h)) + 0.4;
        float e = (x.x - cx) / sqrt(1.0 + pente * pente);
        float f = 1.0 - smoothstep(-0.8, 0.8, abs(e) - larg);
        float cote = e / larg;
        vec3 am = ambiance(p);
        float jour = 0.30 + 0.85 * min(lum(am) * 1.7, 1.0);
        float plein = 1.0 - smoothstep(c.z - 0.012 - d.y, c.z + 0.012 + d.y, h);
        vec3 sombre = vec3(0.075, 0.150, 0.045), clair = vec3(0.60, 0.86, 0.22);
        vec3 t = mix(sombre, clair, plein * (0.72 + 0.28 * h) + 0.10 * c.w);
        t *= 0.78 + 0.30 * cote * (cote > 0.0 ? 1.0 : 0.35) + 0.06 * sin(cote * 19.0);
        t *= 1.0 - 0.35 * exp(-cote * cote * 60.0) + 0.25 * exp(-(cote - 0.16) * (cote - 0.16) * 90.0) * plein;
        t = t * jour + am * vec3(0.16, 0.20, 0.08) * (1.0 - abs(cote)) + vec3(0.05, 0.08, 0.0) * c.w;
        /* la nuit, la lune dessine le bord de chaque brin */
        t += vec3(0.20, 0.29, 0.36) * u[4].x * smoothstep(0.10, 0.95, cote) * (0.45 + 0.55 * h);
        f *= smoothstep(0.0, 0.10, h) * b.a;
        return vec4(pow(max(t, v3(0.0)), v3(0.80)) * f, f);
    }
    if (g < 3.5) {                /* goutte de rosee : la foret a l'envers dedans. c = rayon, survol, tremblement */
        vec2 y = x / c.x;
        y.y *= 1.0 + 0.10 * y.y;
        y *= 1.0 + 0.05 * c.z * sin(3.0 * arctan(y.y, y.x) + u[0].z * 24.0);
        float l = length(y);
        float f = 1.0 - smoothstep(1.0 - 1.6 / c.x, 1.0, l);
        vec2 ctr = r.xy / u[0].xy;
        vec3 t = loupe(ctr * 0.5 + v2(0.25) - y * (0.62 + 0.55 * l * l) * vec2(0.52 / asp, 0.42));
        t *= 1.10 - 0.70 * smoothstep(0.55, 1.0, l) * (0.60 - 0.40 * y.y);
        t += v3(0.85) * (1.0 - smoothstep(0.10, 0.20, length((y - vec2(-0.36, -0.44)) * vec2(1.0, 1.35))));
        t += v3(0.25) * (1.0 - smoothstep(0.03, 0.07, length(y - vec2(-0.10, -0.62))));
        t += (ambiance(ctr) * 0.7 + v3(0.12)) * smoothstep(0.10, 0.0, abs(l - 0.82)) * smoothstep(0.25, 0.9, y.y);
        t += v3(0.10) * c.y;
        t += vec3(0.42, 0.54, 0.66) * u[4].x * smoothstep(0.66, 0.97, l) * (0.55 + 0.45 * smoothstep(0.7, -0.7, y.x + y.y));
        float ha = c.y * 0.30 * exp(-max(l - 1.0, 0.0) * 5.0) * (1.0 - f) * step(l, 1.55) * (1.55 - l) * 1.8;
        return vec4(t * f, f) * b.a + vec4(0.75, 1.0, 0.55, 0.0) * ha * b.a;
    }
    if (g < 5.5) {                /* touches : c = enfoncee, energie, frottement, ombre a gauche. d = lumiere de la note */
        bool noire = g > 4.5;
        vec2 s = q * 0.5 + v2(0.5);

        float e = boite(x + vec2(0.0, 6.0), r.zw + vec2(-0.9, 6.0), noire ? 3.0 : 5.0);
        float f = 1.0 - smoothstep(-0.7, 0.7, e);
        vec2 m = vec2(p.x * asp, p.y);
        vec4 o = tex2(m * 0.62 + vec2(-u[5].z * 0.012, u[5].z * 0.009), 0.0);
        vec4 o2 = tex2(m * 2.1 + vec2(-u[5].z * 0.030, u[5].z * 0.012), 0.0);
        float tache = smoothstep(0.34, 0.66, o.r * 0.60 + o2.g * 0.40 + 0.08 * u[4].y);
        vec3 am = ambiance(vec2(p.x, 0.62));
        vec3 sol = mix(vec3(1.0, 0.97, 0.88), am / max(lum(am), 0.05), 0.35);
        float jour = 0.48 + 0.52 * min(lum(am) * 1.8, 1.0);
        vec3 t;
        if (noire) {
            float dos = smoothstep(0.90 + 0.05 * c.x, 0.86 + 0.05 * c.x, s.y);
            float bord = smoothstep(0.0, 0.16, s.x) * smoothstep(1.0, 0.84, s.x);
            t = mix(vec3(0.030, 0.034, 0.028), vec3(0.075, 0.082, 0.070), dos * bord);
            t += sol * dos * bord * tache * 0.26 * jour;
            t += v3(0.10) * smoothstep(0.018, 0.0, abs(s.y - 0.875 - 0.05 * c.x)) * bord * jour;
        } else {
            float lev = smoothstep(0.955, 0.94, s.y + 0.02 * c.x);
            t = vec3(0.96, 0.945, 0.885) * (0.74 + 0.26 * smoothstep(0.0, 0.55, s.y)) * mix(0.72, 1.0, lev);
            t *= 0.94 + 0.06 * tex2(vec2(p.x * asp * 3.0, p.y * 0.35 + c.z), 0.0).g;
            t *= mix(v3(0.74), sol * 1.08, tache * (0.45 + 0.55 * s.y)) * jour + v3(0.035);
            t *= 1.0 - 0.30 * smoothstep(3.0, 0.0, r.z - abs(x.x)) - 0.22 * c.x * (1.0 - s.y);
            t *= 1.0 - 0.45 * (1.0 - smoothstep(0.0, 0.16, s.y));
        }
        /* la note allume la touche par en dessous */
        float eg = c.y * 0.95;
        vec3 vive = max(mix(v3(lum(d.rgb)), d.rgb, 1.5), v3(0.0));
        vec3 lu = vive * eg * (0.42 + 0.80 * exp(-s.y * 2.0));
        t = mix(t, max(t, v3(0.0)) * vive * 0.45 + lu, min(eg * 1.5, 1.0)) + d.rgb * eg * eg * exp(-s.y * 6.0) * 0.7;
        t *= 1.0 - 0.40 * c.x * smoothstep(7.0, 0.0, r.z - abs(x.x));
        t = min(max(t, v3(0.0)), v3(1.0));
        return vec4(pow(t, v3(0.72)) * f, f) * b.a;
    }
    if (g < 6.5) {                /* goutte sur l'objectif : c = rayon, graine, coulee */
        vec2 y = x / c.x;
        float an = arctan(y.y, y.x);
        y *= 1.0 + 0.10 * sin(an * 2.0 + c.y) + 0.06 * sin(an * 3.0 + c.y * 2.7);
        y.x *= 1.0 + 0.35 * c.z * step(y.y, 0.0) * -y.y;
        float l = length(y);
        float f = 1.0 - smoothstep(0.90, 1.0, l);
        vec3 t = loupe(r.xy / u[0].xy * 0.6 + v2(0.2) - y * (0.55 + 0.65 * l * l) * vec2(0.55 / asp, 0.46));
        t *= 1.08 - 0.80 * smoothstep(0.50, 1.0, l) * (0.62 - 0.38 * y.y);
        t += v3(0.75) * (1.0 - smoothstep(0.08, 0.20, length((y - vec2(-0.38, -0.42)) * vec2(1.0, 1.4)))) + b.rgb * smoothstep(0.35, 0.95, l) * smoothstep(-0.2, 0.9, y.y) * 0.45;
        return vec4(t, 1.0) * f * b.a;
    }
    if (g < 7.5) {                /* triangle Lecture */
        float e = max(abs(q.y) * 0.866 + q.x * 0.5 - 0.40, -q.x - 0.72) * r.z;
        return vec4(b.rgb, 1.0) * (1.0 - smoothstep(-0.7, 0.7, e)) * b.a;
    }
    if (g < 8.5) {                /* halo doux */
        float l = dot(q, q);
        return vec4(b.rgb, c.x) * max(exp(-l * 4.0) - 0.0183, 0.0) * b.a;
    }
    if (g < 9.5) {                /* toute l'image, floue. c.x : vue de tout pres, les couleurs montent et la lumiere prend celle du soleil au lieu de blanchir */
        vec3 t = pow(ambiance(p), v3(0.62)), s = u[8].rgb / max(max(u[8].x, u[8].y), max(u[8].z, 0.01));
        float l = lum(t);
        t = mix(t, max(mix(v3(l), t, 1.45), v3(0.0)) * mix(v3(1.0), pow(s, v3(1.6)), smoothstep(0.20, 0.80, l)), c.x);
        return vec4(t * b.rgb, 1.0) * b.a;
    }
    return vec4(tex0(p, 0.0).rgb, 1.0);   /* toute l'image */
}
"#;
