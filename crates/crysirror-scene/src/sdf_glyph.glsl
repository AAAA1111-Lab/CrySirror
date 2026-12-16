// SPDX-License-Identifier: MPL-2.0
// Alpha distance atlas. All widths are normalized distance units.
// glyph = (edge, half stroke width, softness, sharpness multiplier).
uniform sampler2D atlas;
uniform vec4 glyph;
uniform vec4 face;
uniform vec4 stroke;
varying vec2 glyphUv;
varying vec4 vertexTint;
void main() {
    float a = texture2D(atlas, glyphUv).a;
    float aa = max(fwidth(a) / max(glyph.w, 0.01), 1.0/255.0) + glyph.z;
    float inner = clamp((a - glyph.x - glyph.y) / aa + 0.5, 0.0, 1.0);
    float outer = clamp((a - glyph.x + glyph.y) / aa + 0.5, 0.0, 1.0);
    float fill = inner * face.a;
    float border = (outer - inner) * stroke.a;
    vec3 pigment = (face.rgb * vertexTint.rgb * fill + stroke.rgb * border) / max(fill + border, 0.00001);
    gl_FragColor = vec4(pigment, (fill + border) * vertexTint.a);
}
