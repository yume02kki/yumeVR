#version 300 es

uniform mat4 camera;
uniform mat4 place;
uniform vec2 size;

out vec2 in_picture;

void main() {
    // Corners 0 to 3: top left, top right, bottom left, bottom right.
    in_picture = vec2(gl_VertexID % 2, gl_VertexID / 2);
    vec2 from_center = (in_picture - 0.5) * vec2(size.x, -size.y);
    gl_Position = camera * place * vec4(from_center, 0.0, 1.0);
}
