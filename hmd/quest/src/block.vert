#version 300 es

layout(location = 0) in vec3 corner;

uniform mat4 camera;
uniform vec3 center;
uniform vec3 size;

out vec3 position;

void main() {
    position = corner * size + center;
    gl_Position = camera * vec4(position, 1.0);
}
