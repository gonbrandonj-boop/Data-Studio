// The view's shaders: the terrain and the placed models, lit by one directional light and ambient, fogged by distance.
// Row vectors and row-major matrices, as the view's own math (view.rs) makes them.

cbuffer Frame : register(b0)
{
    row_major float4x4 viewProjection;
    float4 eye; // where the fog is measured from
    float4 sunDirection; // toward the light
    float4 sunColor;
    float4 ambient;
    float4 fogColor;
    float4 fogRange; // start, end
    float4 weather; // ground cover, saturation, contrast
};

cbuffer Draw : register(b1)
{
    float4 params; // tile size, textured, alpha test, distance a model is gone at (0: never)
};

Texture2D picture : register(t0);
SamplerState linearWrap : register(s0);

struct Pixel
{
    float4 position : SV_Position;
    float3 world : WORLDPOS;
    float3 normal : NORMAL;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
};

Pixel terrain_vs(float3 position : POSITION, float3 normal : NORMAL)
{
    Pixel o;
    o.position = mul(float4(position, 1.0), viewProjection);
    o.world = position;
    o.normal = normal;
    o.uv = position.xz / params.x;
    o.color = float4(1.0, 1.0, 1.0, 1.0);
    return o;
}

Pixel model_vs(float3 position : POSITION, float3 normal : NORMAL, float2 uv : TEXCOORD, float4 color : COLOR,
               float3 right : RIGHT, float3 up : UP, float3 forward : FORWARD, float3 place : PLACE)
{
    Pixel o;
    float3 world = position.x * right + position.y * up + position.z * forward + place;
    o.position = mul(float4(world, 1.0), viewProjection);
    o.world = world;
    o.normal = normal.x * right + normal.y * up + normal.z * forward;
    o.uv = uv;
    o.color = color;
    return o;
}

float4 ps(Pixel i) : SV_Target
{
    float4 c = params.y > 0.5 ? picture.Sample(linearWrap, i.uv) : float4(0.55, 0.55, 0.52, 1.0);
    // Past half its distance a faded model's alpha cut rises, so it thins out and then is gone.
    float thin = params.w > 0.0 ? saturate(distance(i.world, eye.xyz) / params.w * 2.0 - 1.0) : 0.0;
    if (params.w > 0.0 && thin >= 1.0)
        discard;
    if (params.z > 0.5)
        clip(c.a - lerp(0.5, 1.0, thin));
    c.rgb *= i.color.rgb;
    float length2 = dot(i.normal, i.normal);
    float3 n = length2 > 1e-8 ? i.normal * rsqrt(length2) : float3(0.0, 1.0, 0.0);
    // Snow or frost lies on what faces up.
    c.rgb = lerp(c.rgb, float3(0.93, 0.95, 1.0), weather.x * saturate((n.y - 0.35) / 0.35));
    // Both faces are drawn, so either side of a face takes the light.
    float diffuse = abs(dot(n, sunDirection.xyz));
    float3 lit = c.rgb * (ambient.rgb + sunColor.rgb * diffuse);
    float grey = dot(lit, float3(0.299, 0.587, 0.114));
    lit = saturate((lerp(grey.xxx, lit, weather.y) - 0.5) * weather.z + 0.5);
    float distanceToEye = distance(i.world, eye.xyz);
    float fog = saturate((distanceToEye - fogRange.x) / max(fogRange.y - fogRange.x, 1.0));
    return float4(lerp(lit, fogColor.rgb, fog), 1.0);
}

// The map's effects: pictures already placed in the world, their texture times their colour, blended as their file says.
struct Glow
{
    float4 position : SV_Position;
    float3 world : WORLDPOS;
    float2 uv : TEXCOORD0;
    float4 color : COLOR;
};

Glow effect_vs(float3 position : POSITION, float2 uv : TEXCOORD, float4 color : COLOR)
{
    Glow o;
    o.position = mul(float4(position, 1.0), viewProjection);
    o.world = position;
    o.uv = uv;
    o.color = color;
    return o;
}

float4 effect_ps(Glow i) : SV_Target
{
    // In fog a picture fades away, whatever its blend; per pixel, as the water is one quad far past the fog.
    float fog = saturate((distance(i.world, eye.xyz) - fogRange.x) / max(fogRange.y - fogRange.x, 1.0));
    return picture.Sample(linearWrap, i.uv) * i.color * (1.0 - fog);
}
