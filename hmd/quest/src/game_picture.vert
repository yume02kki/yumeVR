#version 300 es
// Draws one triangle that covers the whole eye, and finds each corner's spot in the picture.

// Where this eye's half is in the picture: left edge, top edge, width, height.
uniform vec4 part;
out vec2 spot;

void main() {
    vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
    // The picture's first row is its top, and OpenGL counts from the bottom.
    spot = part.xy + vec2(corner.x, 1.0 - corner.y) * part.zw;
}
