// The game's own rider: sewn from panels whose edges stay sharp however near they are.
shader_type spatial;
render_mode cull_back;
#ifndef SOLID
stencil_mode write, compare_always, 1; // so that it stays sharp
#endif
#include "own.gdshaderinc"
