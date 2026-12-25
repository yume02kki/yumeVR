#version 300 es

uniform mat4 camera;
uniform vec3 eye;
uniform vec3 start;
uniform vec3 end;

out float across;
out float along;

const float HALF_THICKNESS = 0.0025;

void main() {
    across = float(gl_VertexID % 2) * 2.0 - 1.0;
    along = float(gl_VertexID / 2);

    // Flat, but always turned to the eye, so it looks round.
    vec3 center = mix(start, end, along);
    vec3 sideways = normalize(cross(end - start, eye - center));
    gl_Position = camera * vec4(center + sideways * across * HALF_THICKNESS, 1.0);
}
