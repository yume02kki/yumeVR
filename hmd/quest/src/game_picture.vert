#version 300 es
// Draws one triangle that covers the whole eye. `place` runs from 0 to 1 over the eye, from its
// top left corner.

out vec2 place;

void main() {
    vec2 corner = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
    // The picture's first row is its top, and OpenGL counts from the bottom.
    place = vec2(corner.x, 1.0 - corner.y);
}
