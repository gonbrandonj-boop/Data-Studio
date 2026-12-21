// Highlighting for Direct3D 9 effect files (.fx), the shaders old clients hold: HLSL's own words on CodeMirror's
// C-like tokenizer. The stock `shader` mode knows GLSL's words (vec4, mat4, texture2D), not these.
import { clike } from "@codemirror/legacy-modes/mode/clike";

const words = (list: string): Record<string, true> => Object.fromEntries(list.split(" ").map((word) => [word, true]));

/** `float`, `float3`, `float4x4` and the like for each scalar type. */
const sized = (scalar: string): string =>
  [scalar, ...[1, 2, 3, 4].map((n) => `${scalar}${n}`), ...[1, 2, 3, 4].flatMap((r) => [1, 2, 3, 4].map((c) => `${scalar}${r}x${c}`))].join(" ");

export const HLSL_TYPES = `void string vector matrix ${["bool", "int", "uint", "half", "float", "double"].map(sized).join(" ")}`;

export const HLSL_KEYWORDS =
  "technique pass compile asm sampler sampler1D sampler2D sampler3D samplerCUBE sampler_state texture texture1D texture2D texture3D textureCUBE " +
  "vertexshader pixelshader VertexShader PixelShader struct typedef const static uniform extern shared volatile inline register " +
  "in out inout return if else for while do break continue discard";

export const HLSL_FUNCTIONS =
  "abs acos all any asin atan atan2 ceil clamp clip cos cosh cross ddx ddy degrees determinant distance dot exp exp2 faceforward floor fmod frac " +
  "frexp fwidth isfinite isinf isnan ldexp length lerp lit log log10 log2 max min modf mul noise normalize pow radians reflect refract round rsqrt " +
  "saturate sign sin sincos sinh smoothstep sqrt step tan tanh tex1D tex2D tex2Dbias tex2Dgrad tex2Dlod tex2Dproj tex3D texCUBE texCUBEbias texCUBElod " +
  "texCUBEproj transpose";

export const hlsl = clike({
  name: "hlsl",
  keywords: words(HLSL_KEYWORDS),
  types: words(HLSL_TYPES),
  builtin: words(HLSL_FUNCTIONS),
  blockKeywords: words("technique pass struct for while do if else"),
  atoms: words("true false TRUE FALSE NULL"),
});
