// Original host-integration fixture. Built against UnityEngine.TestShim, not Unity.
using System.Collections;
using UnityEngine;
namespace Fixtures
{
    public class Mover : MonoBehaviour
    {
        public float Speed = 3.0f;
        public void Awake() { Bridge.Record(1); }
        public void Update()
        {
            Vector3 p = transform.position;
            p.x += Speed * Time.deltaTime;
            p.y += 0.25f;
            transform.position = p;
            Bridge.Record(2);
        }
        public IEnumerator Pulse()
        {
            yield return null;
            Bridge.Record(3);
            yield return new WaitForSeconds(0.1f);
            Bridge.Record(4);
        }
    }
    public static class UnityCases
    {
        public static int RunManagedOnly()
        {
            Vector3 p = new Vector3(1, 2, 3) + new Vector3(4, 5, 6);
            return (int)(p.x * 100 + p.y * 10 + p.z);
        }
        public static IEnumerator CreateCoroutine() { return new Mover().Pulse(); }
        public static int RunProbe()
        {
            Bridge.Reset();
            Mover mover = new Mover();
            mover.Awake();
            mover.Update();
            mover.Update();
            IEnumerator coroutine = mover.Pulse();
            int suspended = 0;
            while (coroutine.MoveNext()) suspended++;
            Vector3 p = mover.transform.position;
            return Bridge.Sum() * 1000 + (int)(p.x * 100 + p.y * 10) + suspended * 10;
        }
    }
}
