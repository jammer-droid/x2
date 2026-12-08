data_dir = "/tmp/nomad-data"
bind_addr = "0.0.0.0"
client {
  enabled = true
  servers = ["a:4647"]
  network_interface = "eth0"
  cpu_total_compute = 1000
  memory_total_mb = 160
}
advertise {
  http = "{{ GetInterfaceIP `eth0` }}"
  rpc  = "{{ GetInterfaceIP `eth0` }}"
  serf = "{{ GetInterfaceIP `eth0` }}"
}
