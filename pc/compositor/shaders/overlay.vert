#version 450

layout(push_constant) uniform Push {
    mat4 picture_from_quad;
    vec4 dot;
    vec4 color;
} push;

layout(location = 0) out vec2 place;

const vec2 CORNERS[6] = vec2[](
    vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
    vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0)
);

void main() {
    place = CORNERS[gl_VertexIndex];
    gl_Position = push.picture_from_quad * vec4(place.x - 0.5, 0.5 - place.y, 0.0, 1.0);
}
