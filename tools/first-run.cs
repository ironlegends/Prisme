// Assistant facultatif du ZIP Windows, indépendant du moteur et du runtime Visual C++.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Windows.Forms;

sealed class FirstRun : Form
{
    const string MicrosoftHash = "7ACA0477C32519E54D888102ECF02495C8C05F83D61858A73BF75958DDC29835";
    const string MicrosoftUrl = "https://download.visualstudio.microsoft.com/download/pr/" +
        "c5d455ba-0384-409f-a5c4-c8faba4b0205/" + MicrosoftHash + "/VC_redist.x64.exe";
    readonly string studio, runtime, kit, filter;
    readonly Dictionary<string, string> english = new Dictionary<string, string>();
    readonly Label vc, vcHelp, rgb, rgbHelp, message;
    readonly Button download, getZip;
    internal readonly Button Verify, Choose, Open, Check;
    bool french;
    static readonly Color Mint = Color.FromArgb(136, 234, 205), Gold = Color.FromArgb(255, 195, 119);

    [STAThread]
    static void Main()
    {
        Application.EnableVisualStyles();
        Application.Run(new FirstRun(AppDomain.CurrentDomain.BaseDirectory, Environment.SystemDirectory));
    }

    internal FirstRun(string root, string system)
    {
        studio = Path.Combine(root, "Prisme.exe");
        runtime = Path.Combine(system, "vcruntime140.dll");
        kit = Path.Combine(root, "OpenRGB-1.1-x64");
        filter = Path.Combine(root, "tools", "Prisme.json");
        using (var reader = new StreamReader(Assembly.GetExecutingAssembly().GetManifestResourceStream("start.txt")))
        {
            string line;
            while ((line = reader.ReadLine()) != null)
            {
                var pair = line.Split('|');
                english.Add(pair[0], pair[1]);
            }
        }
        Text = "Prisme";
        Font = new Font("Segoe UI", 10);
        ForeColor = Color.FromArgb(246, 249, 254);
        BackColor = Color.FromArgb(7, 12, 17);
        FormBorderStyle = FormBorderStyle.FixedSingle;
        MaximizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        ShowIcon = false;
        LabelAt(this, 24, 16, 440, "Configurer Prisme", 16);
        ActionAt(this, 520, 16, 112, "English", () => { french = !french; RefreshState(); });
        LabelAt(this, 24, 54, 608, "Sans OpenRGB, explore les scènes et simule le refroidissement hors ligne.");
        var top = Card(96);
        LabelAt(top, 16, 12, 355, "Microsoft Visual C++ x64", 12);
        vc = Status(top);
        vcHelp = LabelAt(top, 16, 42, 576, "");
        download = ActionAt(top, 16, 92, 216, "Télécharger chez Microsoft", () => Process.Start(MicrosoftUrl));
        Verify = ActionAt(top, 242, 92, 210, "Vérifier le fichier…", () => Pick(false));

        var bottom = Card(244);
        LabelAt(bottom, 16, 12, 355, "OpenRGB 1.1  ·  Facultatif", 12);
        rgb = Status(bottom);
        rgbHelp = LabelAt(bottom, 16, 42, 576, "");
        getZip = ActionAt(bottom, 16, 92, 216, "Télécharger OpenRGB", () => Process.Start(Inputs.URL));
        Choose = ActionAt(bottom, 242, 92, 210, "Choisir le ZIP…", () => Pick(true));

        message = LabelAt(this, 24, 392, 608, "");
        message.ForeColor = Color.FromArgb(141, 217, 255);
        CancelButton = ActionAt(this, 24, 444, 106, "Annuler", Close);
        Check = ActionAt(this, 284, 444, 168, "Vérifier à nouveau", RefreshState);
        Open = ActionAt(this, 464, 444, 168, "Ouvrir Prisme", Launch);
        Open.ForeColor = BackColor;
        RefreshState();
    }

    Panel Card(int y)
    {
        var panel = new Panel { Bounds = new Rectangle(24, y, 608, 138), BackColor = Color.FromArgb(21, 29, 38) };
        Controls.Add(panel);
        return panel;
    }

    Label LabelAt(Control parent, int x, int y, int width, string key, int size = 10)
    {
        var label = new Label { Bounds = new Rectangle(x, y, width, 40), Tag = key };
        if (size > 10) label.Height = 30;
        if (size > 10) label.Font = new Font("Segoe UI Semibold", size);
        else label.ForeColor = Color.FromArgb(182, 203, 221);
        parent.Controls.Add(label);
        return label;
    }

    Label Status(Panel parent)
    {
        var label = LabelAt(parent, 370, 14, 222, "");
        label.Height = 26;
        label.TextAlign = ContentAlignment.TopRight;
        return label;
    }

    Button ActionAt(Control parent, int x, int y, int width, string key, Action action)
    {
        var button = new Button { Bounds = new Rectangle(x, y, width, 34), Tag = key,
            BackColor = Color.FromArgb(34, 45, 57), FlatStyle = FlatStyle.Flat };
        button.FlatAppearance.BorderSize = 0;
        button.Click += delegate {
            try { action(); }
            catch (Exception) { message.Text = Tr("Action impossible. Vérifie le chemin et les fichiers ou consulte QUICKSTART.txt."); }
        };
        parent.Controls.Add(button);
        return button;
    }

    string Tr(string key) { return french ? key : english[key]; }

    void Translate(Control parent)
    {
        foreach (Control c in parent.Controls)
        {
            if (!string.IsNullOrEmpty(c.Tag as string)) c.Text = Tr((string)c.Tag);
            if (c.HasChildren) Translate(c);
        }
    }

    void RefreshState()
    {
        Translate(this);
        bool ready = false;
        try { ready = FileVersionInfo.GetVersionInfo(runtime).FileMajorPart >= 14; }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        vc.Text = ready ? Tr("Prêt") : Tr("Requis");
        vc.ForeColor = ready ? Mint : Gold;
        vcHelp.Text = ready ? Tr("Le composant requis pour démarrer Prisme est présent.") :
            Tr("Télécharge et vérifie le fichier. Exécute-le toi-même, puis choisis Vérifier à nouveau.");
        download.Visible = Verify.Visible = !ready;
        download.Parent.Height = ready ? 86 : 138;

        bool found = File.Exists(Path.Combine(kit, "bin", "OpenRGB.exe")) && File.Exists(Path.Combine(kit, "Prisme.json"));
        bool exists = Directory.Exists(kit) || File.Exists(kit);
        bool external = File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                                                "OpenRGB", "OpenRGB.exe"));
        foreach (var process in Process.GetProcessesByName("OpenRGB"))
        {
            process.Dispose();
            external = true;
        }
        rgb.Text = found ? Tr("Kit détecté") : exists ? Tr("Kit incomplet") :
            external ? Tr("Application détectée") : Tr("Kit absent");
        rgb.ForeColor = found || (external && !exists) ? Mint : Gold;
        rgbHelp.Text = found ? Tr("Prisme contrôle le kit avant son lancement dans Appareils. La détection peut modifier les couleurs.") :
            exists ? Tr("Le dossier existe déjà. Pour préparer un nouveau kit, extrais Prisme dans un autre dossier.") :
            external ? Tr("Avec un serveur existant, choisis Vérifier OpenRGB dans Appareils. Le kit reste facultatif.") :
            Tr("Pour plus de périphériques RVB, choisis le ZIP officiel. Le kit sera préparé sans démarrer OpenRGB.");
        getZip.Visible = Choose.Visible = !exists;
        getZip.Parent.Height = exists ? 86 : 138;
        getZip.Parent.Top = download.Parent.Bottom + 10;
        message.Top = getZip.Parent.Bottom + 10;
        Open.Top = Check.Top = ((Button)CancelButton).Top = message.Bottom + 12;
        ClientSize = new Size(656, Open.Bottom + 22);
        bool valid = Matches(studio, Inputs.Studio);
        Open.Enabled = valid && ready;
        Open.BackColor = Open.Enabled ? ForeColor : Color.FromArgb(144, 162, 180);
        message.Text = !valid ? Tr("Prisme.exe absent ou différent. Extrais tout le ZIP dans un nouveau dossier.") :
            ready && exists ? Tr("Dans Prisme, ouvre Découvrir pour essayer une scène en aperçu local.") :
            Tr("Les téléchargements ouvrent ton navigateur. Tu peux aussi choisir des fichiers déjà téléchargés.");
    }

    // Le fichier reste ouvert en lecture seule entre le contrôle et son utilisation.
    static void Verified(string path, string digest, Action<FileStream> use)
    {
        for (var entry = new FileInfo(path).Directory; entry != null; entry = entry.Parent)
            if ((entry.Attributes & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        using (var file = File.OpenRead(path))
        using (var sha = SHA256.Create())
        {
            if (file.Length > 64 * 1024 * 1024 ||
                !BitConverter.ToString(sha.ComputeHash(file)).Replace("-", "").Equals(digest, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException();
            file.Position = 0;
            use(file);
        }
    }

    static bool Matches(string path, string digest)
    {
        try { Verified(path, digest, delegate {}); return true; }
        catch (Exception) { return false; }
    }

    void Launch()
    {
        RefreshState();
        if (!Open.Enabled) return;
        Verified(studio, Inputs.Studio, file => Process.Start(new ProcessStartInfo(studio) {
            UseShellExecute = false, WorkingDirectory = Path.GetDirectoryName(studio)
        }));
        Close();
    }

    void Pick(bool archive)
    {
        using (var dialog = new OpenFileDialog { AutoUpgradeEnabled = false, RestoreDirectory = true,
            Filter = archive ? "OpenRGB 1.1 (*.zip)|*.zip" : "Microsoft Visual C++ x64 (*.exe)|*.exe" })
        {
            if (dialog.ShowDialog(this) != DialogResult.OK) return;
            if (archive) Prepare(dialog.FileName);
            else message.Text = Matches(dialog.FileName, MicrosoftHash)
                ? Tr("Fichier Microsoft vérifié. Lance le fichier sélectionné, installe Visual C++ et vérifie à nouveau.")
                : Tr("Fichier refusé. Utilise le téléchargement Microsoft proposé ici.");
        }
    }

    internal void Prepare(string path)
    {
        try
        {
            Verified(path, Inputs.SHA256, file => Verified(filter, Inputs.FILTRE_SHA256, config => {
                string staging = kit + "." + Guid.NewGuid();
                Directory.CreateDirectory(staging);
                try
                {
                    using (var zip = new ZipArchive(file)) zip.ExtractToDirectory(staging);
                    Directory.Move(Path.Combine(staging, Inputs.PREFIXE), Path.Combine(staging, "bin"));
                    using (var output = File.Open(Path.Combine(staging, "Prisme.json"), FileMode.CreateNew))
                        config.CopyTo(output);
                    Directory.Move(staging, kit);
                }
                finally { if (Directory.Exists(staging)) Directory.Delete(staging, true); }
            }));
            RefreshState();
        }
        catch (InvalidDataException) { message.Text = Tr("ZIP ou filtre refusé. Utilise les fichiers officiels de cette version."); }
    }
}
