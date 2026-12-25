#version 300 es

layout(location = 0) in vec3 corner;
layout(location = 1) in vec3 corner_normal;
layout(location = 2) in vec2 corner_spot;

uniform mat4 camera;
uniform mat4 place;

out vec3 position;
out vec3 normal;
out vec2 spot;

void main() {
    position = vec3(place * vec4(corner, 1.0));
    normal = mat3(place) * corner_normal;
    spot = corner_spot;
    gl_Position = camera * vec4(position, 1.0);
}
