shader_type spatial;
render_mode cull_disabled;
#ifndef SOLID
stencil_mode write, compare_always, 1; // so that it stays sharp
#endif
#include "part.gdshaderinc"
