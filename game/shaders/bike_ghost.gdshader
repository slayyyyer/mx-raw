// The same seen through. ghost_first has been over it before, so only what lies in front shows.
shader_type spatial;
render_mode cull_back, blend_mix, depth_draw_never;
#define SOLID
#include "bike.gdshaderinc"
