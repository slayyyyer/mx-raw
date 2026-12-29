// Strands of hair, each a thin round one, so that light runs along them.
shader_type spatial;
render_mode cull_disabled;
stencil_mode write, compare_always, 1; // so that it stays sharp
#include "hair.gdshaderinc"
