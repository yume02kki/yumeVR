#version 450

// One triangle that covers the whole area being drawn into. `place` runs from 0 to 1 over it.

layout(location = 0) out vec2 place;

void main() {
    place = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));
    gl_Position = vec4(place * 2.0 - 1.0, 0.0, 1.0);
}
