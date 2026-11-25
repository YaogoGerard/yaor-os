#version 100
// Passe d'AGRANDISSEMENT du flou dual Kawase : noyau 8 prises (4 axes x1,
// 4 diagonales x2), divise par 12. Reference : yaor_ui::blur::up.
//_DEFINES_

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

uniform sampler2D tex;
uniform float alpha;
varying vec2 v_coords;

uniform vec2 u_texel;   // 1 / taille de la texture SOURCE (basse resolution)
uniform float u_offset;

void main() {
    vec2 h = 0.5 * u_texel * u_offset; // demi-texel source
    vec4 s = texture2D(tex, v_coords + vec2(-2.0 * h.x, 0.0));
    s += texture2D(tex, v_coords + vec2(-h.x, h.y)) * 2.0;
    s += texture2D(tex, v_coords + vec2(0.0, 2.0 * h.y));
    s += texture2D(tex, v_coords + vec2(h.x, h.y)) * 2.0;
    s += texture2D(tex, v_coords + vec2(2.0 * h.x, 0.0));
    s += texture2D(tex, v_coords + vec2(h.x, -h.y)) * 2.0;
    s += texture2D(tex, v_coords + vec2(0.0, -2.0 * h.y));
    s += texture2D(tex, v_coords + vec2(-h.x, -h.y)) * 2.0;
    gl_FragColor = (s / 12.0) * alpha;
}
