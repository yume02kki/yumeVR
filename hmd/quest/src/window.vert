#version 300 es

uniform vec2 size;
uniform vec2 margin;

// Counted like in the screen files: from the window's top left corner.
out vec2 spot;

void main() {
    // Corners 0 to 3: top left, top right, bottom left, bottom right.
    vec2 corner = vec2(gl_VertexID % 2, gl_VertexID / 2);
    spot = corner * (size + 2.0 * margin) - margin;
    gl_Position = vec4(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
}
