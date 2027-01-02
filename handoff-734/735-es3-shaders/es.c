#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static char* rd(const char* p){FILE*f=fopen(p,"r");fseek(f,0,2);long n=ftell(f);rewind(f);char*b=calloc(n+1,1);fread(b,1,n,f);fclose(f);return b;}
int main(int c,char**v){
 EGLDisplay d=eglGetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA,EGL_DEFAULT_DISPLAY,0); eglInitialize(d,0,0); eglBindAPI(EGL_OPENGL_ES_API);
 EGLint a[]={EGL_CONTEXT_MAJOR_VERSION,3,EGL_CONTEXT_MINOR_VERSION,0,EGL_NONE}; EGLContext x=eglCreateContext(d,EGL_NO_CONFIG_KHR,EGL_NO_CONTEXT,a); eglMakeCurrent(d,0,0,x);
 if(c==1){printf("%s / %s\n",glGetString(GL_VERSION),glGetString(GL_RENDERER));return 0;}
 for(int i=1;i+1<c;i+=2){GLuint p=glCreateProgram();int ok=1;for(int j=0;j<2;j++){GLuint s=glCreateShader(j?GL_FRAGMENT_SHADER:GL_VERTEX_SHADER);const char*t=rd(v[i+j]);glShaderSource(s,1,&t,0);glCompileShader(s);int o;glGetShaderiv(s,GL_COMPILE_STATUS,&o);char l[3000];glGetShaderInfoLog(s,3000,0,l);printf("%s %s\n",o?"ok  ":"FAIL",strrchr(v[i+j],'/')+1);if(!o){printf("%.900s\n",l);ok=0;}glAttachShader(p,s);}
 if(ok){glLinkProgram(p);int o;glGetProgramiv(p,GL_LINK_STATUS,&o);char l[2000];glGetProgramInfoLog(p,2000,0,l);if(!o)printf("LINK FAIL %s\n",l);}}
}
