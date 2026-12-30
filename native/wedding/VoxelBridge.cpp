#include "VoxelBridge.h"
#include "meshoptimizer.h"
#include <algorithm>
#include <vector>

// Greedy quads stop at holes. Only boundaries between air and solid emit faces.
SandMesh sand_mesh(const uint8_t *cells, int width, int height, int depth, float pitch) {
    const int dims[] = {width, height, depth};
    const int strides[] = {1, width, width * height};
    const float offset[] = {-width * 0.5f, 0, -depth * 0.5f};
    std::vector<SandVertex> corners;
    std::vector<unsigned> indices;
    for (int d = 0; d < 3; ++d) {
        int u = (d + 1) % 3, v = (d + 2) % 3;
        int w = dims[u], h = dims[v];
        std::vector<int> mask(w*h);
        for (int k = 0; k <= dims[d]; ++k) {
            for (int y = 0; y < h; ++y) for (int x = 0; x < w; ++x) {
                int i = k*strides[d] + x*strides[u] + y*strides[v];
                int before = k > 0 && cells[i-strides[d]];
                int after = k < dims[d] && cells[i];
                mask[y*w+x] = before - after;
            }
            for (int y = 0; y < h; ++y) for (int x = 0; x < w; ++x) {
                int sign = mask[y*w+x];
                if (!sign) continue;
                int end = x+1, top = y+1;
                while (end < w && mask[y*w+end] == sign) ++end;
                while (top < h && std::all_of(mask.begin()+top*w+x, mask.begin()+top*w+end,
                                              [sign](int a) { return a == sign; })) ++top;
                for (int j = y; j < top; ++j)
                    std::fill(mask.begin()+j*w+x, mask.begin()+j*w+end, 0);
                unsigned start = unsigned(corners.size());
                for (int i = 0; i < 4; ++i) {
                    SandVertex vert{};
                    vert.position[d] = (k+offset[d])*pitch;
                    vert.position[u] = ((i&1 ? end : x)+offset[u])*pitch;
                    vert.position[v] = ((i&2 ? top : y)+offset[v])*pitch;
                    vert.normal[d] = float(sign);
                    vert.uv[0] = vert.position[u]*0.56f;
                    vert.uv[1] = vert.position[v]*0.56f;
                    corners.push_back(vert);
                }
                for (unsigned j : {0u,1u,2u,2u,1u,3u})
                    indices.push_back(start + j);
                // Flip winding for the back face.
                if (sign < 0) for (size_t j = indices.size()-6; j < indices.size(); j+=3)
                    std::swap(indices[j+1], indices[j+2]);
            }
        }
    }
    if (indices.empty()) return {};
    std::vector<unsigned> remap(corners.size());
    size_t count = meshopt_generateVertexRemap(remap.data(), indices.data(), indices.size(),
                                              corners.data(), corners.size(), sizeof(SandVertex));
    SandMesh mesh{new SandVertex[count], new unsigned[indices.size()], count, indices.size()};
    meshopt_remapIndexBuffer(mesh.indices, indices.data(), indices.size(), remap.data());
    meshopt_remapVertexBuffer(mesh.vertices, corners.data(), corners.size(), sizeof(SandVertex), remap.data());
    meshopt_optimizeVertexCache(mesh.indices, mesh.indices, indices.size(), count);
    meshopt_optimizeVertexFetch(mesh.vertices, mesh.indices, indices.size(), mesh.vertices, count, sizeof(SandVertex));
    return mesh;
}
void sand_release(SandMesh mesh) {
    delete[] mesh.vertices;
    delete[] mesh.indices;
}
