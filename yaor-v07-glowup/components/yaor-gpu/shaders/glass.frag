#version 100
// Composition du VERRE : fond floute (tex) decoupe sous le rectangle, teinte
// adaptative, reflet de haut, filet speculaire eclaire d'en haut, grain, le
// tout dans un rectangle arrondi anti-aliase, sortie PREMULTIPLIEE.
// Reference : yaor_ui::glass::paint (memes formules, memes constantes).
//_DEFINES_

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

uniform sampler2D tex;
uniform float alpha;
varying vec2 v_coords;

uniform vec2 u_src_origin;  // coin haut-gauche de la decoupe, en uv du fond
uniform vec2 u_src_extent;  // taille de la decoupe, en uv du fond
uniform vec2 u_rect;        // taille du rectangle de verre, en pixels
uniform float u_radius;     // rayon des coins, en pixels
uniform vec4 u_tint;        // rgb 0..1, a = opacite du theme
uniform vec4 u_border;      // rgb 0..1, a = opacite du filet
uniform float u_saturation;
uniform float u_highlight;
uniform float u_grain;
uniform vec2 u_origin_px;   // position ecran du coin du rectangle (grain)

float rrect_cov(vec2 p, vec2 size, float r) {
    float dx = max(max(r - p.x, p.x - (size.x - r)), 0.0);
    float dy = max(max(r - p.y, p.y - (size.y - r)), 0.0);
    if (dx == 0.0 && dy == 0.0) return 1.0;
    float d = (dx > 0.0 && dy > 0.0) ? sqrt(dx * dx + dy * dy) : max(dx, dy);
    return clamp(0.5 + r - d, 0.0, 1.0);
}

// profondeur signee a l'interieur du rectangle arrondi (>0 dedans)
float depth_in(vec2 p, vec2 size, float r) {
    vec2 c = size * 0.5;
    vec2 h = c - vec2(r);
    vec2 q = abs(p - c) - h;
    float outside = length(max(q, vec2(0.0)));
    float inside = min(max(q.x, q.y), 0.0);
    return -(outside + inside - r);
}

float hash_noise(vec2 ip) {
    // grain deterministe par pixel (hash flottant : pas d'operations binaires
    // en GLSL ES 1.00 - visuellement equivalent, pas identique au CPU)
    return fract(sin(dot(ip, vec2(12.9898, 78.233))) * 43758.5453) * 2.0 - 1.0;
}

void main() {
    // position locale dans le rectangle, en pixels (centre de pixel)
    vec2 t = (v_coords - u_src_origin) / u_src_extent;
    vec2 p = t * u_rect;
    float r = min(u_radius, min(u_rect.x, u_rect.y) * 0.5);
    float cov = rrect_cov(p, u_rect, r);

    vec3 c = texture2D(tex, v_coords).rgb * 255.0;
    // saturation du fond floute
    float l = dot(c, vec3(0.299, 0.587, 0.114));
    c = clamp(vec3(l) + (c - vec3(l)) * u_saturation, 0.0, 255.0);

    // teinte ADAPTATIVE : monte sur fond clair pour le contraste du texte
    float lum = dot(c, vec3(0.299, 0.587, 0.114));
    float boost = clamp((lum - 70.0) / 185.0, 0.0, 1.0) * 0.60;
    float a_eff = u_tint.a + (1.0 - u_tint.a) * boost;
    c = c * (1.0 - a_eff) + (u_tint.rgb * 255.0) * a_eff;

    // reflet de verre : voile blanc qui s'estompe vers le bas
    float ty = clamp(p.y / max(u_rect.y, 1.0), 0.0, 1.0);
    float sheen = u_highlight * 0.10 * (1.0 - ty) * (1.0 - ty);
    c += (255.0 - c) * sheen;

    // filet speculaire eclaire d'en haut + halo interne doux
    float depth = depth_in(p, u_rect, r);
    float half_h = max(u_rect.y * 0.5, 1.0);
    float ny = clamp((p.y - half_h) / half_h, -1.0, 1.0);
    float lit = clamp(0.55 - 0.45 * ny, 0.12, 1.0);
    float line = clamp(1.0 - max(depth - 0.5, 0.0), 0.0, 1.0);
    float g = clamp(1.0 - depth / 7.0, 0.0, 1.0);
    float glow = g * g * 0.18 * u_highlight;
    float rim_k = clamp(u_border.a * lit * line + glow * lit * max(u_border.a, 0.2), 0.0, 1.0);
    c += ((u_border.rgb * 255.0) - c) * rim_k;

    if (u_grain > 0.0) {
        c += hash_noise(floor(p) + u_origin_px) * u_grain * 5.0;
    }

    c = clamp(c, 0.0, 255.0) / 255.0;
    gl_FragColor = vec4(c * cov, cov) * alpha;
}
