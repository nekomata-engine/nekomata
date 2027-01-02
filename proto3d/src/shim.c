// The few calls nekomata makes, over R3D. Plain numbers and pointers only, so
// that the Rust side needs none of R3D's types.
#include <r3d/r3d.h>
#include <raymath.h>
#include <rlgl.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

#define MAX_PLAYERS 256 // animated copies of one model in a frame
#define LAMPS 8

typedef struct {
    R3D_Model model;
    R3D_AnimationLib anims;
    R3D_AnimationPlayer* players[MAX_PLAYERS]; // one pose each, made when first needed
    int used;
    int triangles;
} P3dModel;

static struct {
    R3D_ShadowMap sun, lamps[LAMPS];
    R3D_Cubemap sky;
    R3D_AmbientMap ambient;
    int lampCount, lampShadows;
    int triangles, draws;
    // With no sky, R3D still writes every pixel of its target, the empty ones
    // with alpha 0. So the scene gets a texture of its own, which is then
    // blended over the 2D drawing so far.
    RenderTexture own;
    bool overlay;
} S;

bool p3d_init(int width, int height, int shadowSize)
{
    R3D_SetHint(R3D_HINT_DEFAULT_VIEWPORT_WIDTH, width);
    R3D_SetHint(R3D_HINT_DEFAULT_VIEWPORT_HEIGHT, height);
    R3D_SetHint(R3D_HINT_SHADOW_PAGE_SIZE, shadowSize);
    if (!R3D_Init()) return false;

    S.sun = R3D_LoadShadowMap(R3D_LIGHT_DIR, shadowSize);
    S.sun.softness = 0.04f;
    return true;
}

void p3d_close(void)
{
    if (S.own.id) UnloadRenderTexture(S.own);
    R3D_Close();
    memset(&S, 0, sizeof(S));
}

// The sky, and the light it gives from all around.
void p3d_sky(const float* sunDir)
{
    R3D_ProceduralSky p = R3D_PROCEDURAL_SKY_BASE;
    p.skyTopColor = (Color) {52, 104, 178, 255};
    p.skyHorizonColor = (Color) {176, 200, 222, 255};
    p.groundBottomColor = (Color) {120, 132, 140, 255};
    p.groundHorizonColor = (Color) {176, 200, 222, 255};
    p.sunDirection = (Vector3) {sunDir[0], sunDir[1], sunDir[2]};
    p.sunColor = (Color) {255, 240, 214, 255};
    p.sunSize = 2.5f * DEG2RAD;
    S.sky = R3D_GenProceduralSky(512, p);
    S.ambient = R3D_GenAmbientMap(S.sky, R3D_AMBIENT_ILLUMINATION | R3D_AMBIENT_REFLECTION);

    R3D_Environment* env = R3D_GetEnvironment(NULL);
    env->background.sky = S.sky;
    env->ambient.map = S.ambient;
    env->ambient.energy = 0.6f;
    env->tonemap.mode = R3D_TONEMAP_ACES;
}

P3dModel* p3d_model_load(const void* bytes, int size)
{
    P3dModel* m = calloc(1, sizeof(*m));
    m->model = R3D_LoadModelFromMemoryEx(".glb", bytes, size, 0, &m->anims);
    if (m->model.meshCount == 0) { free(m); return NULL; }
    for (int i = 0; i < m->model.meshCount; i++)
    {
        R3D_Mesh mesh = m->model.meshes[i];
        m->triangles += (mesh.indexCount > 0 ? mesh.indexCount : mesh.vertexCount) / 3;
    }
    return m;
}

int p3d_model_triangles(const P3dModel* m) { return m->triangles; }
int p3d_model_anims(const P3dModel* m) { return m->anims.count; }
const char* p3d_model_anim_name(const P3dModel* m, int i) { return m->anims.animations[i].name; }
int p3d_model_bones(const P3dModel* m) { return m->model.skeleton.boneCount; }

// `aa`: 0 none, 1 FXAA, 2 SMAA.
void p3d_begin(unsigned fbo, unsigned texture, int width, int height, const float* eye, const float* look, float fov, int aa, bool sky)
{
    rlDrawRenderBatchActive();
    S.overlay = !sky;
    R3D_Environment* env = R3D_GetEnvironment(NULL);
    env->background.sky = sky ? S.sky : (R3D_Cubemap) {0};
    env->background.color = sky ? GRAY : BLANK;
    if (S.overlay && S.own.id == 0)
    {
        S.own = LoadRenderTexture(width, height);
        rlEnableFramebuffer(fbo);
    }
    R3D_SetAntiAliasingMode(NULL, (R3D_AntiAliasingMode)aa);
    R3D_Camera camera = R3D_CAMERA_BASE;
    camera.position = (Vector3) {eye[0], eye[1], eye[2]};
    camera.fovy = fov;
    camera.nearPlane = 0.1;
    camera.farPlane = 300.0;
    R3D_CameraLookAt(&camera, (Vector3) {look[0], look[1], look[2]}, (Vector3) {0, 1, 0});

    RenderTexture target = {.id = fbo};
    target.texture = (Texture) {.id = texture, .width = width, .height = height, .mipmaps = 1,
                                .format = PIXELFORMAT_UNCOMPRESSED_R8G8B8A8};
    target.depth = (Texture) {.width = width, .height = height, .mipmaps = 1};
    R3D_BeginPro(NULL, camera, S.overlay ? S.own : target, (Rectangle) {0});
    S.lampCount = S.triangles = S.draws = 0;
}

void p3d_sun(const float* dir, float energy, bool shadows)
{
    R3D_Light light = R3D_CreateDirLight((Vector3) {dir[0], dir[1], dir[2]}, (Color) {255, 244, 226, 255}, energy);
    light.range = 40.0f;
    if (shadows) R3D_PushLightEx(light, S.sun, true);
    else R3D_PushLight(light);
}

void p3d_lamp(const float* pos, const float* rgb, float range, float energy, bool shadows)
{
    int i = S.lampCount++;
    Color color = {(unsigned char)(rgb[0] * 255), (unsigned char)(rgb[1] * 255), (unsigned char)(rgb[2] * 255), 255};
    R3D_Light light = R3D_CreateOmniLight((Vector3) {pos[0], pos[1], pos[2]}, range, color, energy);
    if (!shadows || i >= LAMPS) { R3D_PushLight(light); return; }
    while (S.lampShadows <= i) S.lamps[S.lampShadows++] = R3D_LoadShadowMap(R3D_LIGHT_OMNI, 512);
    R3D_PushLightEx(light, S.lamps[i], true);
}

// `anim` below 0 draws the model at rest.
void p3d_model_draw(P3dModel* m, const float* pos, float turn, float scale, int anim, float time)
{
    Vector3 at = {pos[0], pos[1], pos[2]};
    Quaternion rotation = {0, sinf(turn / 2), 0, cosf(turn / 2)};
    Vector3 size = {scale, scale, scale};
    S.triangles += m->triangles;
    S.draws++;
    if (anim < 0 || anim >= m->anims.count || m->used >= MAX_PLAYERS)
    {
        R3D_DrawModelEx(m->model, at, rotation, size);
        return;
    }
    if (m->players[m->used] == NULL)
    {
        R3D_AnimationPlayer* p = malloc(sizeof(*p));
        *p = R3D_LoadAnimationPlayer(m->model.skeleton, m->anims);
        m->players[m->used] = p;
    }
    R3D_AnimationPlayer* p = m->players[m->used++];
    R3D_Animation* a = &m->anims.animations[anim];
    float length = a->duration / (a->ticksPerSecond > 0 ? a->ticksPerSecond : 1);
    R3D_SetAnimationLoop(p, anim, true);
    R3D_PlayAnimation(p, anim);
    R3D_SetAnimationTime(p, anim, fmodf(time, length));
    R3D_ComputeAnimationPose(p);
    R3D_UploadAnimationPose(p);
    R3D_DrawAnimatedModelEx(m->model, *p, at, rotation, size);
}

void p3d_end(void)
{
    R3D_End();
    if (!S.overlay) return;
    float w = S.own.texture.width, h = S.own.texture.height;
    BeginBlendMode(BLEND_ALPHA_PREMULTIPLY);
    DrawTextureRec(S.own.texture, (Rectangle) {0, 0, w, -h}, (Vector2) {0, 0}, WHITE);
    EndBlendMode();
}
void p3d_model_frame_over(P3dModel* m) { m->used = 0; }
int p3d_triangles(void) { return S.triangles; }
int p3d_draws(void) { return S.draws; }

// ---- With no window: the plain data of a model, and a capsule against it.

R3D_ModelData* p3d_data_load(const void* bytes, int size)
{
    R3D_ModelData* d = malloc(sizeof(*d));
    *d = R3D_LoadModelDataFromMemory(".glb", bytes, size, 0);
    if (d->meshCount == 0) { free(d); return NULL; }
    return d;
}

void p3d_data_unload(R3D_ModelData* d) { R3D_UnloadModelData(*d); free(d); }

int p3d_data_triangles(const R3D_ModelData* d)
{
    int n = 0;
    for (int i = 0; i < d->meshCount; i++) {
        R3D_MeshData m = d->meshes[i].data;
        n += (m.indexCount > 0 ? m.indexCount : m.vertexCount) / 3;
    }
    return n;
}

int p3d_data_anims(const R3D_ModelData* d) { return d->animLib.count; }
int p3d_data_bones(const R3D_ModelData* d) { return d->skeleton.boneCount; }

// Sweeps a standing capsule (its feet at `feet`) along `move`: the share of
// the way until it hits, 1 when it doesn't, and the normal there.
float p3d_data_sweep(const R3D_ModelData* d, const float* feet, float radius, float height, const float* move, float* normal)
{
    R3D_Capsule c = {
        .start = {feet[0], feet[1] + radius, feet[2]},
        .end = {feet[0], feet[1] + height - radius, feet[2]},
        .radius = radius,
    };
    float best = 1.0f;
    for (int i = 0; i < d->meshCount; i++)
    {
        R3D_SweepCollision hit = R3D_SweepCapsuleMesh(c, (Vector3) {move[0], move[1], move[2]}, d->meshes[i].data, MatrixIdentity());
        if (hit.hit && hit.time < best)
        {
            best = hit.time;
            normal[0] = hit.normal.x; normal[1] = hit.normal.y; normal[2] = hit.normal.z;
        }
    }
    return best;
}

float p3d_data_ray(const R3D_ModelData* d, const float* from, const float* dir)
{
    Ray ray = {{from[0], from[1], from[2]}, {dir[0], dir[1], dir[2]}};
    float best = -1.0f;
    for (int i = 0; i < d->meshCount; i++)
    {
        RayCollision hit = R3D_RaycastMesh(ray, d->meshes[i].data, MatrixIdentity());
        if (hit.hit && (best < 0 || hit.distance < best)) best = hit.distance;
    }
    return best;
}

// ---- For the screen: what draws.

#include <glad.h>
const char* p3d_gpu(void) { return (const char*)glGetString(GL_RENDERER); }
