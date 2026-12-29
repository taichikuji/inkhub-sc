# Headless regressions run natively and under qemu-arm on Max.
# build-crengine.sh compares both targets before publishing the engine.

add_executable(crengine_shim_test shim_test.c)
target_link_libraries(crengine_shim_test PRIVATE crengine_shim)
target_compile_options(crengine_shim_test PRIVATE -Wall -Wextra)

install(TARGETS crengine_shim_test RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})

foreach(test_name css_compat table_fit font_fallback numeric_variant epub_tables has_type prose_alignment jpeg_scaled epub_identity cache_budget anchor_position book_navigation selector_candidates image_dimensions stylesheet_text semantic_list_breaks)
    add_executable(crengine_${test_name}_test ${test_name}_test.cpp)
    target_include_directories(crengine_${test_name}_test PRIVATE ${CRENGINE_NG_INCLUDE_DIR} ${CMAKE_INSTALL_PREFIX}/include)
    target_link_libraries(crengine_${test_name}_test PRIVATE crengine_shim)
    target_compile_options(crengine_${test_name}_test PRIVATE -Wall -Wextra)
    install(TARGETS crengine_${test_name}_test RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
endforeach()

# The JPEG sizing regression exercises the pinned private decoder callback.
target_include_directories(crengine_jpeg_scaled_test PRIVATE ${CRE_SHIM_ENGINE_SOURCE}/src)

target_include_directories(crengine_cache_budget_test PRIVATE ${CRE_SHIM_ENGINE_SOURCE}/src)
