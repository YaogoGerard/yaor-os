#version 100
// Passe de REDUCTION du flou dual Kawase : noyau 5 prises (centre x4 + 4
// diagonales), divise par 8. Definition de reference : yaor_ui::blur::down.
//_DEFINES_

#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif

uniform sampler2D tex;
uniform float alpha;
varying vec2 v_coords;

uniform vec2 u_texel;   // 1 / taille de la texture SOURCE
uniform float u_offset; // ecartement des prises, en texels source

void main() {
    vec2 o = u_texel * u_offset;
    vec4 s = texture2D(tex, v_coords) * 4.0;
    s += texture2D(tex, v_coords - o);
    s += texture2D(tex, v_coords + o);
    s += texture2D(tex, v_coords + vec2(o.x, -o.y));
    s += texture2D(tex, v_coords - vec2(o.x, -o.y));
    gl_FragColor = (s / 8.0) * alpha;
}
