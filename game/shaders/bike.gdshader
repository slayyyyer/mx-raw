// The game's own bike: every part in one piece, with what it is made of written on it.
shader_type spatial;
render_mode cull_back;
#ifndef SOLID
stencil_mode write, compare_always, 1; // so that it stays sharp
#endif
#include "bike.gdshaderinc"
