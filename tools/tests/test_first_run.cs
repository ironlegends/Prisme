// Exerce le dialogue hors ligne sans ouvrir le studio ni modifier Windows.
using System;
using System.IO;
using System.Windows.Forms;

[assembly: System.Reflection.AssemblyFileVersion("14.50.1.0")]

static class FirstRunTest
{
    [STAThread]
    static void Main()
    {
        string root = AppDomain.CurrentDomain.BaseDirectory;
        string studio = Path.Combine(root, "Prisme.exe");
        string zip = Path.Combine(root, "invalid.zip");
        using (var form = new FirstRun(root, root))
        {
            form.Show();
            if (form.Open.Enabled || !form.Verify.Visible) throw new Exception("Missing runtime");
            File.Copy(typeof(FirstRunTest).Assembly.Location,
                      Path.Combine(root, "vcruntime140.dll"));
            form.Check.PerformClick();
            if (!form.Open.Enabled || !form.Choose.Visible) throw new Exception("Optional OpenRGB");
            File.WriteAllText(zip, "invalid");
            form.Prepare(zip);
            if (Directory.Exists(Path.Combine(root, "OpenRGB-1.1-x64"))) throw new Exception("Bad ZIP");
            File.AppendAllText(studio, "changed");
            form.Check.PerformClick();
            if (form.Open.Enabled) throw new Exception("Changed studio");
            ((Button)form.CancelButton).PerformClick();
            if (form.Visible) throw new Exception("Cancel");
        }
    }
}
