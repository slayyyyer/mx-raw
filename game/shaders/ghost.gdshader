// The lap to beat, seen through. ghost_first has been over it before, so only what lies in front shows.
shader_type spatial;
render_mode cull_disabled, blend_mix, depth_draw_never;
#define SOLID
#include "part.gdshaderinc"
