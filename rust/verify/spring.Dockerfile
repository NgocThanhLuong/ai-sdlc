# Python for the engine, JDK and Maven for the project: copied, so no package mirror is needed.
FROM maven:3.9-eclipse-temurin-21 AS java
FROM python:3.12-bookworm
COPY --from=java /opt/java/openjdk /opt/java/openjdk
COPY --from=java /usr/share/maven /usr/share/maven
# In the temurin image `cacerts` is a link into /etc: copy the file it points to as well.
COPY --from=java /opt/java/openjdk/lib/security/cacerts /opt/java/openjdk/lib/security/cacerts
ENV JAVA_HOME=/opt/java/openjdk PATH=/opt/java/openjdk/bin:/usr/share/maven/bin:/usr/local/bin:/usr/bin:/bin
