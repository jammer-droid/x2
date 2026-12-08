job "x2-node" {
  datacenters = ["dc1"]
  type = "batch"
  parameterized { payload = "forbidden" }
  group "node" {
    network {
      mode = "host"
      port "metrics" {}
    }
    restart {
      attempts = 0
      mode = "fail"
    }
    reschedule {
      attempts = 0
      unlimited = false
    }
    service {
      provider = "nomad"
      name = "x2-node"
      port = "metrics"
    }
    task "node" {
      driver = "exec"
      artifact { source = "http://artifacts:8080/node.tgz" }
      config {
        command = "local/node"
        args = ["--config", "local/node.toml"]
      }
      template {
        destination = "local/node.toml"
        data = <<EOT
hub_addr = "hub:9001"
metrics_addr = "{{ env "NOMAD_ADDR_metrics" }}"
EOT
      }
      resources {
        cpu = 400
        memory = 32
      }
    }
  }
}
