// SPDX-License-Identifier: MPL-2.0
// Compile as UnityEngine.CoreModule.dll with mcs -target:library.
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace UnityEngine {
    public struct Vector3 { public float x, y, z; }
    public struct Color { public float r, g, b, a; }
}
namespace UnityEngine.Rendering {
    public struct SphericalHarmonicsL2 {
        public float shr0, shr1, shr2, shr3, shr4, shr5, shr6, shr7, shr8;
        public float shg0, shg1, shg2, shg3, shg4, shg5, shg6, shg7, shg8;
        public float shb0, shb1, shb2, shb3, shb4, shb5, shb6, shb7, shb8;

        [MethodImpl(MethodImplOptions.InternalCall)]
        static extern void EvaluateInternal(ref SphericalHarmonicsL2 sh, Vector3[] directions, [Out] Color[] results);
        [MethodImpl(MethodImplOptions.InternalCall)]
        public extern void Evaluate(Vector3[] directions, Color[] results);

        public static int Run(bool legacy) {
            var sh = new SphericalHarmonicsL2 { shr0=2, shg0=1, shg1=0.5f, shb0=1, shb6=0.25f };
            var dirs = new Vector3[] {
                new Vector3 { y=1 }, new Vector3 { y=-1 }, new Vector3 { z=1 }
            };
            var results = new Color[3];
            var alias = results;
            if (legacy) sh.Evaluate(dirs, results);
            else EvaluateInternal(ref sh, dirs, results);
            if (alias[0].r != 2 || alias[0].g != 1.5f || alias[0].b != 0.75f) return 1;
            if (alias[1].g != 0.5f || alias[2].b != 1.5f) return 2;
            if (alias[0].a != 1 || alias[1].a != 1 || alias[2].a != 1) return 3;
            sh.shr0 = 0.25f;
            if (legacy) sh.Evaluate(dirs, results);
            else EvaluateInternal(ref sh, dirs, results);
            if (alias[2].r != 0.25f || dirs[1].y != -1 || sh.shb6 != 0.25f) return 4;
            return 0;
        }
    }
}
