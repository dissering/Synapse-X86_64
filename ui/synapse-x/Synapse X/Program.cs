using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Linq;
using System.Windows.Forms;

namespace Synapse_X
{
    internal static class Program
    {
                     
                                                     
                      
        [STAThread]
        static void Main(string[] args)
        {
            if (args != null && args.Length > 0 &&
                string.Equals(args[0], "--mcp", StringComparison.OrdinalIgnoreCase))
            {
                Environment.ExitCode = McpServer.Run();
                return;
            }
                                                                  
            var currentProcess = Process.GetCurrentProcess();
            var runningProcesses = Process.GetProcessesByName(currentProcess.ProcessName)
                                          .Where(p => p.Id != currentProcess.Id && p.MainModule.FileName.Equals(currentProcess.MainModule.FileName, StringComparison.OrdinalIgnoreCase));

            foreach (var process in runningProcesses)
            {
                                                  
                process.Kill();
                process.WaitForExit();
            }

                                                                                 
                                                                                 
                                                              
            UserDataPaths.Initialize();
            Directory.SetCurrentDirectory(UserDataPaths.Root);

                                                             
            AppDomain.CurrentDomain.AssemblyResolve += new ResolveEventHandler(CurrentDomain_AssemblyResolve);

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new SynapseX());
        }

        private static Assembly CurrentDomain_AssemblyResolve(object sender, ResolveEventArgs args)
        {
                                                
            string libFolderPath = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "lib");

                                    
            string assemblyName = new AssemblyName(args.Name).Name + ".dll";
            string assemblyPath = Path.Combine(libFolderPath, assemblyName);

                                                               
            if (File.Exists(assemblyPath))
            {
                return Assembly.LoadFrom(assemblyPath);
            }

                                                        
            return null;
        }
    }
}
