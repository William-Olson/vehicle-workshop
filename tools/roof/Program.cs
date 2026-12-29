using System.Numerics;
using System.Text.Json;
using OpenSix.Core.Formats.Gtav;
using OpenSix.Core.Formats.Gta6;

// Sample the original clip and independently decode the VISE writer's result.
if (args.Length != 5)
    throw new ArgumentException("Expected source.ycd source_hi.yft converted.zft clip output-directory");
var (ycd, yft, zft, clipName, output) = (args[0], args[1], args[2], args[3], args[4]);
var dict = "va_" + Path.GetFileNameWithoutExtension(zft);
var clip = YcdFile.Load(File.ReadAllBytes(ycd)).Clips.Single(c => c.Name == clipName);
var part = clip.Parts.Single();
var anim = part.Animation;
if (part.Rate != 1 || part.StartTime != 0 || Math.Abs(part.EndTime - anim.Duration) > 0.00001 ||
    anim.FrameCount < 2 || anim.Duration <= 0 || anim.Tracks.Any(t => t.Track > 1))
    throw new InvalidDataException("Expected one full-length rotation/translation clip at its original speed.");
var source = Drawable.LoadAll(File.ReadAllBytes(yft), yft).First().Skeleton
    ?? throw new InvalidDataException("Missing source skeleton");
var rig = ReadWorkshopRig(zft);
var motion = anim.DecodeMotion();
var tracks = new List<Track>();
var frames = anim.FrameCount;
var fps = (frames - 1) / (double)anim.Duration;
foreach (var group in anim.Tracks.Select((t, i) => (t, i)).GroupBy(x => x.t.BoneTag))
{
    var bone = source.Bones.SingleOrDefault(b => b.Tag == group.Key);
    if (bone == null) { Console.Error.WriteLine($"Source skeleton lacks animation tag {group.Key}. Check the YFT."); Environment.ExitCode = 1; return; }
    var target = rig.SingleOrDefault(b => string.Equals(b.Name, bone.Name, StringComparison.OrdinalIgnoreCase));
    if (target == null) { Console.Error.WriteLine($"Converted skeleton lacks {bone.Name}. Check the ZFT."); Environment.ExitCode = 1; return; }

    if (bone.Parent < 0) throw new InvalidDataException("Root animation is unsupported.");
    var parent = source.Bones[bone.Parent].Name;
    int ancestor = target.Parent;
    while (ancestor >= 0 && !string.Equals(rig[ancestor].Name, parent, StringComparison.OrdinalIgnoreCase))
    {
        if (!rig[ancestor].Name.EndsWith("_mover", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException($"Unexpected parent for {bone.Name}: {rig[ancestor].Name}");
        ancestor = rig[ancestor].Parent;
    }
    if (ancestor < 0 || !Matrix4x4.Invert(bone.Local, out var inverse))
        throw new InvalidDataException($"Incompatible bind pose for {bone.Name}");

    // Row vectors. A converted window has a new intermediate mover. Apply its
    // parent-space correction to every sample, including the rotation.
    var correction = inverse * target.Local;
    foreach (var (track, index) in group)
    {
        bool rotation = track.Track == 1;
        var keys = new float[frames][];
        for (int f = 0; f < frames; f++)
        {
            var v = motion.Sample(index, (float)(f / fps));
            if (rotation)
            {
                var q = Quaternion.Normalize(Quaternion.CreateFromRotationMatrix(correction) *
                    new Quaternion(v.X, v.Y, v.Z, v.W));
                keys[f] = [q.X, q.Y, q.Z, q.W];
            }
            else
            {
                var p = Vector3.Transform(new Vector3(v.X, v.Y, v.Z), correction);
                keys[f] = [p.X, p.Y, p.Z];
            }
        }
        tracks.Add(new Track(target.Id, rotation ? "boneRotation" : "boneTranslation", keys));
    }
}
var spec = new { dict, clips = new[] { new { name = clipName, fps, frames, root_space = "native", tracks } } };
Directory.CreateDirectory(output);
var specPath = Path.Combine(output, dict + ".vanim.json");
File.WriteAllText(specPath, JsonSerializer.Serialize(spec));
Console.WriteLine($"{dict}/{clipName}: {frames} frames at {fps:F3} fps, {tracks.Count} tracks, {tracks.Select(t => t.bone).Distinct().Count()} bones");

var dest = Path.Combine(output, dict + ".zcd");
if (!File.Exists(dest)) return;
var bytes = File.ReadAllBytes(dest);
var decoded = Gta6ClipDictionary.Load(bytes[16..], BitConverter.ToUInt64(bytes, 8));
var result = decoded.Clips.Single();
var written = result.Animations.Single();
if (decoded.Name != dict || (uint)result.Key != clip.Hash || written.FrameCount != frames ||
    Math.Abs(result.Duration - clip.Duration) > 1e-5 || written.Tracks.Count != tracks.Count)
    throw new InvalidDataException($"Clip mismatch: {decoded.Name} {result.Name} {result.Key:x} {result.Duration} {written.FrameCount}");
var playback = written.DecodeMotion();
double maxAngle = 0, maxDistance = 0;
foreach (var tr in tracks)
{
    bool rot = tr.kind == "boneRotation";
    uint kind = rot ? 0x98E1750C : 0xF791A95F;
    int index = Enumerable.Range(0, tracks.Count).Single(i =>
        written.Tracks[i].BoneId == tr.bone && written.Tracks[i].Type == kind);
    for (int f = 0; f < frames; f++)
    {
        var a = tr.keyframes[f];
        var b = playback.ReadFrame(index, f);
        if (rot)
        {
            var q = new Vector4(a[0], a[1], a[2], a[3]);
            if (Math.Abs(b.Length() - 1) > 0.001) throw new InvalidDataException("Invalid quaternion");
            var chord = Math.Min(Vector4.Distance(q, b), Vector4.Distance(q, -b));
            maxAngle = Math.Max(maxAngle, 4 * Math.Asin(chord / 2) * 180 / Math.PI);
        }
        else maxDistance = Math.Max(maxDistance, Vector3.Distance(new(a[0], a[1], a[2]), new(b.X, b.Y, b.Z)));
    }
}
Console.WriteLine($"Decoded {tracks.Count * frames} values. Peak local errors {maxDistance * 1000:F4} mm, {maxAngle:F5} degrees");
if (!(maxDistance < 0.001 && maxAngle < 0.1)) throw new InvalidDataException("Round-trip tolerance exceeded");

// Compare in vehicle coordinates as well. This catches e.g. double-counting
// the window mover even if the intermediate track data round-trips perfectly.
var pairs = anim.Tracks.Select(t => t.BoneTag).Distinct().Select(tag => {
    int src = source.Bones.FindIndex(b => b.Tag == tag);
    int dst = rig.FindIndex(b => string.Equals(b.Name, source.Bones[src].Name, StringComparison.OrdinalIgnoreCase));
    return (src, dst);
}).ToArray();
var srcIndices = anim.Tracks.Select(t => source.Bones.FindIndex(b => b.Tag == t.BoneTag)).ToArray();
var dstIndices = written.Tracks.Select(t => rig.FindIndex(b => b.Id == t.BoneId)).ToArray();
double peak = 0;
string worst = "";
for (int f = 0; f < frames; f++)
{
    var left = source.Bones.Select(b => b.Local).ToArray();
    var right = rig.Select(b => b.Local).ToArray();
    for (int i = 0; i < srcIndices.Length; i++)
        Place(ref left[srcIndices[i]], motion.Sample(i, (float)(f / fps)), anim.Tracks[i].Track == 1);
    for (int i = 0; i < dstIndices.Length; i++)
        Place(ref right[dstIndices[i]], playback.ReadFrame(i, f), written.Tracks[i].Format == 0);
    for (int i = 0; i < left.Length; i++)
        if (source.Bones[i].Parent >= 0) left[i] *= left[source.Bones[i].Parent];
    for (int i = 0; i < right.Length; i++)
        if (rig[i].Parent >= 0) right[i] *= right[rig[i].Parent];
    foreach (var (src, dst) in pairs)
    {
        double distance = Vector3.Distance(left[src].Translation, right[dst].Translation);
        if (!double.IsFinite(distance)) throw new InvalidDataException("Nonfinite joint position");
        if (distance > peak) { peak = distance; worst = $"{rig[dst].Name} at frame {f}"; }
    }
}
Console.WriteLine($"Maximum joint position difference {peak * 1000:F4} mm ({worst})");
if (peak > 0.001) throw new InvalidDataException("Model-space tolerance exceeded");

static void Place(ref Matrix4x4 transform, Vector4 v, bool rotation)
{
    var p = transform.Translation;
    if (rotation) transform = Matrix4x4.CreateFromQuaternion(new(v.X, v.Y, v.Z, v.W));
    transform.Translation = rotation ? p : new Vector3(v.X, v.Y, v.Z);
}

static List<Gta6Bone> ReadWorkshopRig(string path)
{
    var data = File.ReadAllBytes(path);
    if (BitConverter.ToUInt32(data, 0) != 0x38435352)
        throw new InvalidDataException("Expected loose RSC8");
    var file = Gta6DrawableFile.Load(data[16..], BitConverter.ToUInt64(data, 8), Gta6DrawableFile.FragmentKind);
    var skeleton = file.Drawables.First().Skeleton ?? throw new InvalidDataException("Missing target skeleton");
    return skeleton.Bones.ToList();
}

record Track(uint bone, string kind, float[][] keyframes);
