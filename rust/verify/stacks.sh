#!/bin/sh
# Runs inside a container: makes a small real project, installs ai-sdlc into it and runs its commands.
# Usage: sh /verify/stacks.sh fastapi|spring
set -u
export PATH="$PATH:/tmp/target/debug"
git config --global user.name t
git config --global user.email t@t.invalid
git config --global --add safe.directory '*'
mkdir -p /tmp/shop && cd /tmp/shop && git init -q
if [ "$1" = fastapi ]; then
  mkdir -p app tests
  printf 'fastapi==0.115.6\nhttpx==0.28.1\npytest==8.3.4\n' > requirements.txt
  printf '' > app/__init__.py
  printf 'from fastapi import FastAPI\n\napp = FastAPI()\n\n\n@app.get("/health")\ndef health():\n    return {"ok": True}\n' > app/main.py
  printf 'from fastapi.testclient import TestClient\n\nfrom app.main import app\n\n\ndef test_health():\n    assert TestClient(app).get("/health").json() == {"ok": True}\n' > tests/test_health.py
  printf '[pytest]\npythonpath = .\n' > pytest.ini
  pip install -q -r requirements.txt 2>&1 | grep -v -i 'warning\|notice'
else
  mkdir -p src/main/java/demo src/test/java/demo
  cat > pom.xml <<'POM'
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <parent>
    <groupId>org.springframework.boot</groupId>
    <artifactId>spring-boot-starter-parent</artifactId>
    <version>3.4.1</version>
  </parent>
  <groupId>demo</groupId>
  <artifactId>shop</artifactId>
  <version>0.1.0</version>
  <properties><java.version>21</java.version></properties>
  <dependencies>
    <dependency><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter</artifactId></dependency>
    <dependency><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter-test</artifactId><scope>test</scope></dependency>
  </dependencies>
</project>
POM
  printf 'package demo;\n\nimport org.springframework.boot.autoconfigure.SpringBootApplication;\n\n@SpringBootApplication\npublic class App {\n    static int total(int a, int b) {\n        return a + b;\n    }\n}\n' > src/main/java/demo/App.java
  printf 'package demo;\n\nimport static org.junit.jupiter.api.Assertions.assertEquals;\n\nimport org.junit.jupiter.api.Test;\nimport org.springframework.boot.test.context.SpringBootTest;\n\n@SpringBootTest\nclass AppTest {\n    @Test\n    void adds() {\n        assertEquals(3, App.total(1, 2));\n    }\n}\n' > src/test/java/demo/AppTest.java
fi
git add -A && git commit -qm base
python3 /repo/scripts/sdlc.py init /tmp/shop --preset default
echo "== commands"; python3 -c 'import json; c=json.load(open(".ai-sdlc/project.json")); print(c["profiles"], c["commands"])'
for name in build unit security; do
  echo "== run $name"; python3 scripts/sdlc.py run "$name"; echo "exit $?"
done
echo "== guard"
printf '{"tool_name":"Bash","tool_input":{"command":"git push origin main"},"cwd":"/tmp/shop"}' | aisdlc guard tool; echo "exit $?"
