#version 300 es

layout(location = 0) in vec3 corner;

uniform mat4 camera;
uniform mat4 place;

out vec3 position;

void main() {
    position = (place * vec4(corner, 1.0)).xyz;
    gl_Position = camera * vec4(position, 1.0);
}
