{{- define "tp.name" -}}
{{- if contains .Chart.Name .Release.Name -}}
{{- .Release.Name | trunc 50 | trimSuffix "-" -}}
{{- else -}}
{{- printf "%s-%s" .Release.Name .Chart.Name | trunc 50 | trimSuffix "-" -}}
{{- end -}}
{{- end -}}

{{- define "tp.labels" -}}
app.kubernetes.io/name: {{ .Chart.Name }}
app.kubernetes.io/instance: {{ .Release.Name }}
app.kubernetes.io/version: {{ .Chart.AppVersion | quote }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
helm.sh/chart: {{ printf "%s-%s" .Chart.Name .Chart.Version | quote }}
{{- end -}}

{{- define "tp.selector" -}}
app.kubernetes.io/name: {{ .Chart.Name }}
app.kubernetes.io/instance: {{ .Release.Name }}
{{- end -}}

{{- define "tp.secret" -}}
{{- default (include "tp.name" .) .Values.existingSecret -}}
{{- end -}}

{{- define "tp.podSecurity" -}}
runAsNonRoot: true
runAsUser: 65532
runAsGroup: 65532
fsGroup: 65532
fsGroupChangePolicy: OnRootMismatch
seccompProfile: { type: RuntimeDefault }
{{- end -}}

{{- define "tp.containerSecurity" -}}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
capabilities:
  drop: [ALL]
{{- end -}}

{{- define "tp.placement" -}}
{{- with .Values.imagePullSecrets }}
imagePullSecrets: {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.nodeSelector }}
nodeSelector: {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.tolerations }}
tolerations: {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.affinity }}
affinity: {{- toYaml . | nindent 2 }}
{{- end }}
{{- end -}}

{{/* Environment shared by the GUI and its scheduler. */}}
{{- define "tp.panelEnv" -}}
- name: APP_URL
  value: {{ required "panelUrl is required" .Values.panelUrl | quote }}
- name: APP_KEY
  valueFrom: { secretKeyRef: { name: {{ include "tp.secret" . }}, key: app-key } }
- name: TP_ADMIN_EMAIL
  value: {{ .Values.admin.email | quote }}
- name: TP_ADMIN_PASSWORD
  valueFrom: { secretKeyRef: { name: {{ include "tp.secret" . }}, key: admin-password } }
- name: TP_REQUIRE_2FA
  value: {{ .Values.security.require2fa | quote }}
- name: TP_GATE_URL
  value: http://{{ include "tp.name" . }}-gate-admin:7001
- name: TP_GATE_TOKEN
  valueFrom: { secretKeyRef: { name: {{ include "tp.secret" . }}, key: gate-token } }
- name: TP_PUBLIC_PAGE
  value: {{ .Values.panel.publicPage | quote }}
{{- with .Values.sso }}
{{- if .enabled }}
- name: TP_OIDC_ISSUER
  value: {{ required "sso.issuer is required" .issuer | quote }}
- name: TP_OIDC_CLIENT_ID
  value: {{ .clientId | quote }}
- name: TP_OIDC_CLIENT_SECRET
  valueFrom: { secretKeyRef: { name: {{ include "tp.secret" $ }}, key: oidc-client-secret } }
- name: TP_OIDC_NAME
  value: {{ .name | quote }}
- name: TP_OIDC_ALLOWED_GROUPS
  value: {{ join "," .allowedGroups | quote }}
- name: TP_OIDC_OPERATOR_GROUPS
  value: {{ join "," .operatorGroups | quote }}
- name: TP_OIDC_ADMIN_GROUPS
  value: {{ join "," .adminGroups | quote }}
- name: TP_OIDC_LINK_BY_EMAIL
  value: {{ .linkByEmail | quote }}
{{- end }}
{{- end }}
{{- if eq .Values.panel.database.type "postgres" }}
- name: DB_CONNECTION
  value: postgres
- name: DATABASE_URL
  valueFrom: { secretKeyRef: { name: {{ include "tp.secret" . }}, key: database-url } }
{{- end }}
{{- end -}}

{{- define "tp.ingress" -}}
{{- $ := .root }}
{{- $name := .name }}
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: {{ .name }}
  labels: {{- include "tp.labels" $ | nindent 4 }}
  {{- with .ingress.annotations }}
  annotations: {{- toYaml . | nindent 4 }}
  {{- end }}
spec:
  {{- with .ingress.className }}
  ingressClassName: {{ . | quote }}
  {{- end }}
  {{- if .ingress.tls.enabled }}
  tls:
    - hosts: [{{ .ingress.host | quote }}]
      secretName: {{ default (printf "%s-tls" .name) .ingress.tls.secretName }}
  {{- end }}
  rules:
    - host: {{ .ingress.host | quote }}
      http:
        paths:
          {{- range default (list "/") .ingress.paths }}
          - path: {{ . }}
            pathType: Prefix
            backend:
              service:
                name: {{ $name }}
                port: { name: http }
          {{- end }}
{{- end -}}
