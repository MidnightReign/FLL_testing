# TEMPLATE: copy to deploy.config.psd1 (git-ignored) and put your real values there, never here.
# Settings for deploy/deploy.ps1. Any of these can also be passed as a parameter, e.g. -Server 1.2.3.4
@{
    Server    = 'waterwatch.example.com'                                  # SSH host (static IP or DNS name)
    SshUser   = 'ubuntu'
    KeyPath   = '~\.ssh\your-lightsail-key.pem'              # Lightsail SSH key (~ = your home folder)
    Domain    = 'waterwatch.example.com'                                  # public HTTPS hostname Caddy serves
    WebLogin  = 'your-login'                                                  # basic-auth user name (used by -Setup)
    WslDistro = 'Ubuntu'                                                # WSL distro that builds the Linux binary
}
