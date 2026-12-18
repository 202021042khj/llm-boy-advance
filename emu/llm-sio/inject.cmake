# Injects emu/llm-sio into the mGBA WASM build without editing third_party/mgba.
# Passed by scripts/build-wasm.sh as -DCMAKE_PROJECT_mGBA_INCLUDE=<this file>,
# so CMake includes it right after project(mGBA). The real work is deferred to
# the end of the top-level CMakeLists.txt, after src/platform/wasm defined mgba.js.
set(LLM_SIO_DIR "${CMAKE_CURRENT_LIST_DIR}")

function(llm_sio_inject)
	if(NOT TARGET mgba.js)
		message(FATAL_ERROR "llm-sio: target mgba.js not found (not an Emscripten build?)")
	endif()
	target_sources(mgba.js PRIVATE "${LLM_SIO_DIR}/llm-sio.c")
	target_include_directories(mgba.js PRIVATE "${LLM_SIO_DIR}")
	target_link_options(mgba.js PRIVATE
		"-Wl,--wrap=GBASIOReset"
		"-Wl,--wrap=GBAIODeserialize"
		# Same list as src/platform/wasm/CMakeLists.txt plus HEAPU32 for the JS pump.
		"-sEXPORTED_RUNTIME_METHODS=FS,cwrap,addFunction,removeFunction,HEAPU32")
	message(STATUS "llm-sio: injected into mgba.js")
endfunction()

cmake_language(DEFER DIRECTORY "${CMAKE_SOURCE_DIR}" CALL llm_sio_inject)
